//! Files in YAML, as values and with their places.
//!
//! This reads what people and agents write into settings: blocks, lists, texts of every kind, and comments. Anchors,
//! aliases, tags, and several documents in one file are refused, because a change in one place could mean something in
//! another one. Words and numbers mean what they mean in YAML 1.1, where `off` and `no` are `false`.

use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;

use crate::setup::Value;

/// More than what settings have, and far from the end of the stack.
const DEEPEST: usize = 100;

/// Programs that read YAML look no further for the colon of a name.
const LONGEST_NAME: usize = 1000;

const BLANKS: [char; 2] = [' ', '\t'];

#[derive(Debug)]
pub struct Node {
    pub span: Range<usize>,
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    Map(Layout, Vec<Part>),
    List(Layout, Vec<Part>),
    Text(String),
    /// A number, a date, `true`, `false`, or `null`.
    Plain(String),
}

/// How a map or a list is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Each part on lines of its own, which begin at this column.
    Lines(usize),
    /// In brackets.
    Brackets,
    /// Only a name with nothing behind it. Settings have that for a map that is still empty.
    Nothing,
}

/// An entry of a map, or an item of a list.
#[derive(Debug)]
pub struct Part {
    /// Empty for an item.
    pub key: String,
    /// Whether the name is a text. Without quotes, `123` and `on` are none, and programs do not find them by a text.
    pub is_text: bool,
    /// From the name to the end of its colon, or the dash of an item. Empty for an item in brackets.
    pub head: Range<usize>,
    pub value: Node,
    /// Where the comma behind it is.
    pub comma: Option<usize>,
}

impl Part {
    pub fn is_named(&self, name: &str) -> bool {
        self.is_text && self.key == name
    }
}

/// A name before its colon.
struct Name {
    key: String,
    is_text: bool,
    /// Where the colon ends.
    end: usize,
}

const UNREADABLE: &str =
    "this looks like a number or a date, and is none. Put it into quotes when it is a text";

/// Some programs give up on a number with some thousand digits.
const LONGEST_NUMBER: usize = 1_000;

/// What cannot be read, and where it is.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrong {
    pub at: usize,
    pub what: &'static str,
}

/// Reads a whole file. One without anything in it has no value.
///
/// # Errors
///
/// Fails for what is no YAML, and for what this does not read.
pub fn parse(text: &str) -> Result<Option<Node>, Wrong> {
    if let Some(wrong) = text.char_indices().find_map(|(at, letter)| unseen(text, at, letter)) {
        return Err(wrong);
    }

    let mut parser = Parser::new(text, if text.starts_with('\u{feff}') { 3 } else { 0 });

    parser.skip(false)?;

    if parser.is_mark("---") {
        parser.at += 3;
        parser.end_of_value()?;
        parser.skip(false)?;
    }

    if parser.at == text.len() {
        return Ok(None);
    }

    let root = parser.block(None, DEEPEST)?;

    parser.skip(false)?;

    if parser.at < text.len() {
        return Err(parser.wrong("this line does not fit to the ones above it"));
    }

    Ok(Some(root))
}

/// What is wrong with a letter that most editors do not show.
fn unseen(text: &str, at: usize, letter: char) -> Option<Wrong> {
    // Programs that read YAML begin a new line there, also at the end of a comment.
    let is_line_end = match letter {
        '\r' => !text[at..].starts_with("\r\n"),
        letter => matches!(letter, '\u{85}' | '\u{2028}' | '\u{2029}'),
    };

    // With one of these, they read nothing of the file.
    let is_refused = (letter.is_control() && !matches!(letter, '\t' | '\n' | '\r'))
        || matches!(letter, '\u{fffe}' | '\u{ffff}')
        // Some programs take one of these behind the start for nothing, and others for a letter.
        || (letter == '\u{feff}' && at > 0);

    let what = if is_line_end {
        "a line ends here in a way that most editors do not show"
    } else if is_refused {
        "a file in YAML cannot have this character, which most editors do not show"
    } else {
        return None;
    };

    Some(Wrong { at, what })
}

/// Reads a file. `target` is what people call the agent that it is for. Each entry with a `null` goes to `left`, by the
/// names that lead to it.
///
/// # Errors
///
/// Fails for what is no YAML with names, and tells it without anything from the file.
pub fn read(text: &str, target: &str, left: &mut Vec<String>) -> Result<Value, String> {
    let root = parse(text).map_err(|wrong| {
        let line = text[..wrong.at].matches('\n').count() + 1;

        format!("line {line} is nothing that Keela can read: {}", wrong.what)
    })?;

    match root {
        None => Ok(Value::Map(Vec::new())),

        Some(root @ Node { kind: Kind::Map(..), .. }) => {
            Ok(value_of(&root, "", left).unwrap_or(Value::Map(Vec::new())))
        }

        Some(_) => Err(format!("it has no names with values, so {target} cannot read it either")),
    }
}

/// A whole number. One that begins with a zero is written in eights in YAML 1.1.
fn number(word: &str) -> Option<i64> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let is_in_eights = digits.len() > 1 && digits.starts_with('0');

    i64::from_str_radix(word, if is_in_eights { 8 } else { 10 }).ok()
}

fn value_of(node: &Node, place: &str, left: &mut Vec<String>) -> Option<Value> {
    Some(match &node.kind {
        Kind::Text(text) => Value::Text(text.clone()),

        Kind::Plain(word) => match word.as_str() {
            "null" => return None,
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            // No setting takes a date or a number in another system, and both only have to be named.
            word => number(word).map_or_else(|| Value::Decimal(word.to_owned()), Value::Int),
        },

        Kind::Map(_, parts) => {
            let mut entries = Vec::new();

            // Beside `"on"`, an `on` is another name for YAML, and no text. A setting has the text.
            let texts: HashSet<_> =
                parts.iter().filter(|part| part.is_text).map(|part| &part.key).collect();

            for part in parts.iter().filter(|part| part.is_text || !texts.contains(&part.key)) {
                let place = if place.is_empty() {
                    part.key.clone()
                } else {
                    format!("{place}.{}", part.key)
                };

                match value_of(&part.value, &place, left) {
                    Some(value) => entries.push((part.key.clone(), value)),
                    None => left.push(place),
                }
            }

            Value::Map(entries)
        }

        // A list is one entry, because its order can count.
        Kind::List(_, parts) => {
            let mut inside = Vec::new();
            let items: Option<Vec<_>> =
                parts.iter().map(|part| value_of(&part.value, "", &mut inside)).collect();

            if !inside.is_empty() {
                return None;
            }

            Value::List(items?)
        }
    })
}

/// What a word without quotes means.
pub fn meaning(word: &str) -> Kind {
    match word {
        "" | "~" | "null" | "Null" | "NULL" => return Kind::Plain("null".to_owned()),

        "y" | "Y" | "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON" => {
            return Kind::Plain("true".to_owned());
        }

        "n" | "N" | "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => {
            return Kind::Plain("false".to_owned());
        }

        _ => {}
    }

    if is_number(word) {
        Kind::Plain(word.trim_start_matches('+').replace('_', ""))
    } else if is_date(word) {
        Kind::Plain(word.to_owned())
    } else {
        Kind::Text(word.to_owned())
    }
}

fn is_number(word: &str) -> bool {
    let all = |text: &str, is_fine: fn(u8) -> bool| {
        !text.is_empty() && text.bytes().all(|byte| byte == b'_' || is_fine(byte))
    };

    let is_digits = |text: &str| !text.starts_with('_') && all(text, |byte| byte.is_ascii_digit());

    let is_sixtieth = |text: &str| {
        matches!(text.len(), 1 | 2)
            && text.bytes().all(|byte| byte.is_ascii_digit())
            && (text.len() == 1 || text.as_bytes()[0] < b'6')
    };

    let body = word.strip_prefix(['+', '-']).unwrap_or(word);

    if matches!(body, ".inf" | ".Inf" | ".INF") || matches!(word, ".nan" | ".NaN" | ".NAN") {
        return true;
    }

    if let Some(rest) = body.strip_prefix("0x") {
        return all(rest, |byte| byte.is_ascii_hexdigit());
    }

    if let Some(rest) = body.strip_prefix("0b") {
        return all(rest, |byte| matches!(byte, b'0' | b'1'));
    }

    // Hours, minutes, and seconds are one number, so `12:30` is 750.
    if let Some((first, rest)) = body.split_once(':') {
        let rest = rest.split_once('.').map_or(rest, |(rest, part)| {
            if part.is_empty() || is_digits(part) { rest } else { "" }
        });

        let is_first = is_digits(first) && (body.contains('.') || !first.starts_with('0'));

        return is_first && rest.split(':').all(is_sixtieth);
    }

    let (number, exponent) = match body.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (body, None),
    };

    let is_exponent = exponent.is_none_or(|text| {
        let text = text.strip_prefix(['+', '-']).unwrap_or(text);

        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    });

    is_exponent
        && match number.split_once('.') {
            Some(("", part)) => is_digits(part) && body == word && exponent.is_none(),

            Some((whole, part)) => {
                is_digits(whole) && (part.is_empty() || all(part, |byte| byte.is_ascii_digit()))
            }

            None if exponent.is_some() => is_digits(number),

            // With a zero in front, it counts in eights.
            None => {
                is_digits(number) && (!number.starts_with('0') || all(number, |byte| byte < b'8'))
            }
        }
}

fn is_date(word: &str) -> bool {
    let numbers = |text: &str, sizes: [Range<usize>; 3], by: char| {
        let parts: Vec<_> = text.split(by).collect();

        parts.len() == 3
            && parts.iter().zip(sizes).all(|(part, size)| {
                size.contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
            })
    };

    let Some((day, time)) = word.split_once(['T', 't', ' ', '\t']) else {
        return numbers(word, [4..5, 2..3, 2..3], '-');
    };

    let time = time.trim_start_matches(BLANKS);
    let end = time.find(|letter: char| !letter.is_ascii_digit() && letter != ':');

    numbers(day, [4..5, 1..3, 1..3], '-')
        && numbers(&time[..end.unwrap_or(time.len())], [1..3, 2..3, 2..3], ':')
}

/// Whether programs find a value for a word, and do not give up on the whole file because of it.
fn is_readable(word: &str) -> bool {
    if is_number(word) {
        let digits = word.trim_start_matches(['+', '-']);

        let digits =
            digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0b")).unwrap_or(digits);

        return word.len() <= LONGEST_NUMBER
            && digits.contains(|letter: char| letter.is_ascii_alphanumeric());
    }

    // For some programs, a number can begin with a `_`, and then it has no digits, or is no text.
    let sign = word.trim_start_matches(['+', '-', '.']);

    let is_almost_number = sign.len() < word.len()
        && sign.starts_with('_')
        && sign.bytes().all(|byte| byte == b'_' || byte.is_ascii_digit());

    // A `=` stands for a value that is written elsewhere.
    word != "=" && !is_almost_number && (!is_date(word) || is_day(word))
}

/// Whether there is such a day, and such a time on it.
fn is_day(word: &str) -> bool {
    let mut numbers = word
        .split(|letter: char| !letter.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(u32::MAX));

    let mut next = || numbers.next().unwrap_or_default();
    let (year, month, day) = (next(), next(), next());
    let (hour, minute, second) = (next(), next(), next());

    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        1..=12 => 31,
        _ => 0,
    };

    let zone = word.split_once(':').and_then(|(_, time)| time.split_once(['+', '-']));
    let mut zone = zone.map_or("", |(_, zone)| zone).split(':');
    let mut in_zone = || zone.next().map_or(0, |part| part.trim().parse().unwrap_or(0));
    let (zone_hour, zone_minute) = (in_zone(), in_zone());

    // At both ends, another time zone would lead out of what programs can count.
    (2..=9998).contains(&year)
        && (1..=days).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60
        && zone_hour < 24
        && zone_minute < 60
}

/// The names of one map.
#[derive(Default)]
struct Names {
    texts: HashSet<String>,
    /// Those that are no text, by what they mean. Programs take `yes` and `on` for one name, and `1` for the same as both.
    others: HashSet<Option<i64>>,
}

impl Names {
    /// Fails when a name could be there already, because nobody could say which of them is meant.
    fn add(&mut self, key: &str, is_text: bool) -> Result<(), &'static str> {
        let meant = match meaning(key) {
            Kind::Plain(word) if word == "true" => Some(1),
            Kind::Plain(word) if word == "false" => Some(0),
            Kind::Plain(word) => number(&word),
            _ => None,
        };

        let is_unclear =
            !self.others.is_empty() && (meant.is_none() || self.others.contains(&None));

        if !is_text && is_unclear {
            return Err(
                "this name can be the same as another one here. Put both of them into quotes",
            );
        }

        let is_new =
            if is_text { self.texts.insert(key.to_owned()) } else { self.others.insert(meant) };

        is_new.then_some(()).ok_or("this name is there twice")
    }
}

struct Parser<'t> {
    text: &'t str,
    at: usize,
    /// How far the start of a line was looked for, and where the last one was.
    line: Cell<(usize, usize)>,
}

impl<'t> Parser<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn next(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn wrong(&self, what: &'static str) -> Wrong {
        Wrong { at: self.at, what }
    }

    fn new(text: &'t str, at: usize) -> Self {
        Self { text, at, line: Cell::new((at, at)) }
    }

    /// The same at another place.
    fn from(&self, at: usize) -> Self {
        Self { text: self.text, at, line: self.line.clone() }
    }

    fn line_start(&self) -> usize {
        let (seen, start) = self.line.get();

        // A line can be as long as the file, so only what is new is looked at.
        let start = if self.at < seen {
            self.text[..self.at]
                .rfind('\n')
                .map_or_else(|| self.text.find(|c| c != '\u{feff}').unwrap_or(0), |end| end + 1)
        } else {
            self.text[seen..self.at].rfind('\n').map_or(start, |end| seen + end + 1)
        };

        self.line.set((self.at, start));
        start
    }

    fn column(&self) -> usize {
        self.at - self.line_start()
    }

    /// Whether the line begins with this mark, which would end the document or begin one.
    fn is_mark(&self, mark: &str) -> bool {
        self.column() == 0
            && self
                .rest()
                .strip_prefix(mark)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']))
    }

    fn skip_blanks(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start_matches(BLANKS).len();
    }

    /// Whether only a comment can be before the end of the line. A `#` right behind a letter begins none.
    fn is_at_end(&self) -> bool {
        let is_apart =
            self.text[..self.at].ends_with([' ', '\t', '\n', '\u{feff}']) || self.at == 0;

        match self.next() {
            None | Some('\n') => true,
            Some('\r') => self.rest().starts_with("\r\n"),
            Some('#') => is_apart,
            _ => false,
        }
    }

    fn end_of_value(&mut self) -> Result<(), Wrong> {
        self.skip_blanks();

        if self.is_at_end() {
            Ok(())
        } else {
            Err(self.wrong("nothing can follow a value on its line"))
        }
    }

    /// Goes to the next value, behind blanks, lines, and comments.
    fn skip(&mut self, is_in_brackets: bool) -> Result<(), Wrong> {
        loop {
            self.skip_blanks();

            if !self.is_at_end() {
                break;
            }

            // The programs that read YAML refuse a line with nothing but a tab.
            let is_line = !self.rest().starts_with('#')
                && self.text[self.line_start()..self.at].trim_matches(' ').starts_with('\t');

            if is_line && !is_in_brackets {
                return Err(self.wrong("only spaces can be in front of a line, and here is a tab"));
            }

            match self.rest().find('\n') {
                Some(end) => self.at += end + 1,

                None => {
                    self.at = self.text.len();
                    return Ok(());
                }
            }
        }

        let before = &self.text[self.line_start()..self.at];

        if !is_in_brackets && before.trim_matches(BLANKS).is_empty() && before.contains('\t') {
            return Err(self.wrong("only spaces can be in front of a line, and here is a tab"));
        }

        if self.is_mark("...") || (self.is_mark("---") && !self.is_first()) {
            return Err(self.wrong("several documents in one file cannot be read"));
        }

        Ok(())
    }

    /// Whether nothing but comments stands before this.
    fn is_first(&self) -> bool {
        let before = self.text[..self.at].trim_start_matches('\u{feff}');

        before.lines().all(|line| {
            let line = line.trim();

            line.is_empty() || line.starts_with('#')
        })
    }

    fn is_dash(&self) -> bool {
        self.rest()
            .strip_prefix('-')
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']))
    }

    /// A value on lines of its own. Its lines are further in than `around`.
    fn block(&mut self, around: Option<usize>, deeper: usize) -> Result<Node, Wrong> {
        let Some(deeper) = deeper.checked_sub(1) else {
            return Err(self.wrong("too many values are inside of each other"));
        };

        if self.is_dash() {
            self.list(deeper)
        } else if self.name(false)?.is_some() {
            self.map(deeper)
        } else {
            let value = self.single(around, deeper)?;

            self.end_of_value()?;

            Ok(value)
        }
    }

    fn map(&mut self, deeper: usize) -> Result<Node, Wrong> {
        let start = self.at;
        let column = self.column();
        let mut names = Names::default();
        let mut parts: Vec<Part> = Vec::new();

        loop {
            let Some(Name { key, is_text, end }) = self.name(false)? else {
                return Err(self.wrong("a name with a colon has to be here"));
            };

            names.add(&key, is_text).map_err(|what| self.wrong(what))?;

            let head = self.at..end;

            self.at = end;

            let value = self.value_of_name(column, deeper)?;

            self.at = value.span.end;
            parts.push(Part { key, is_text, head, value, comma: None });

            if !self.goes_on(column)? {
                break;
            }
        }

        let end = parts.last().map_or(start, |part| part.value.span.end);

        Ok(Node { span: start..end, kind: Kind::Map(Layout::Lines(column), parts) })
    }

    /// Whether the next line has one more part of what begins at this column.
    fn goes_on(&mut self, column: usize) -> Result<bool, Wrong> {
        self.skip(false)?;

        if self.at < self.text.len() && self.column() > column {
            return Err(self.wrong("this line is further in than the ones above it"));
        }

        Ok(self.at < self.text.len() && self.column() == column)
    }

    fn value_of_name(&mut self, column: usize, deeper: usize) -> Result<Node, Wrong> {
        let empty = self.at;

        self.skip_blanks();

        if !self.is_at_end() {
            if self.is_dash() {
                return Err(self.wrong("a list has to begin on a line of its own"));
            }

            let value = self.single(Some(column), deeper)?;

            self.end_of_value()?;

            return Ok(value);
        }

        self.skip(false)?;

        // A list can begin right below its name.
        let is_further = self.column() > column || (self.column() == column && self.is_dash());

        if self.at < self.text.len() && is_further {
            return self.block(Some(column), deeper);
        }

        Ok(Node { span: empty..empty, kind: Kind::Map(Layout::Nothing, Vec::new()) })
    }

    fn list(&mut self, deeper: usize) -> Result<Node, Wrong> {
        let start = self.at;
        let column = self.column();
        let mut parts: Vec<Part> = Vec::new();

        loop {
            let head = self.at..self.at + 1;

            self.at += 1;
            self.skip_blanks();

            let is_empty = self.is_at_end() && {
                self.skip(false)?;

                self.at == self.text.len() || self.column() <= column
            };

            let value = if is_empty {
                Node { span: head.end..head.end, kind: meaning("") }
            } else {
                self.block(Some(column), deeper)?
            };

            self.at = value.span.end;
            parts.push(Part { key: String::new(), is_text: true, head, value, comma: None });

            // The names below a list can begin where it does.
            if !self.goes_on(column)? || !self.is_dash() {
                break;
            }
        }

        let end = parts.last().map_or(start, |part| part.value.span.end);

        Ok(Node { span: start..end, kind: Kind::List(Layout::Lines(column), parts) })
    }

    /// The name that stands here with its colon, and where the colon ends.
    fn name(&self, is_in_brackets: bool) -> Result<Option<Name>, Wrong> {
        let mut parser = self.from(self.at);

        let is_quoted = matches!(self.next(), Some('"' | '\''));

        let key = if is_quoted {
            let key = parser.quoted()?;

            if self.text[self.at..parser.at].contains('\n') {
                return Ok(None);
            }

            key
        } else {
            if !self.is_word(is_in_brackets) {
                return Ok(None);
            }

            parser.at = self.word_end(is_in_brackets);
            self.text[self.at..parser.at].to_owned()
        };

        parser.skip_blanks();

        let is_colon = parser.next() == Some(':')
            && (parser.is_colon(is_in_brackets) || (is_quoted && is_in_brackets));

        if !is_colon {
            return Ok(None);
        }

        if parser.at - self.at > LONGEST_NAME {
            return Err(self.wrong("this name is too long"));
        }

        if is_in_brackets
            && !is_quoted
            && self.text[parser.at + 1..].starts_with([',', '[', ']', '{', '}'])
        {
            return Err(self.wrong("a space has to be behind the colon of this name"));
        }

        if is_in_brackets && !is_quoted && key.starts_with(':') {
            return Err(self.wrong("what begins with a colon has to be in quotes here"));
        }

        if key == "<<" && !is_quoted {
            return Err(self.wrong("a `<<` takes something from elsewhere, which cannot be read"));
        }

        if !is_quoted && !is_readable(&key) {
            return Err(self.wrong(UNREADABLE));
        }

        let is_text = is_quoted || matches!(meaning(&key), Kind::Text(_));

        Ok(Some(Name { key, is_text, end: parser.at + 1 }))
    }

    /// Whether the colon here ends a name, which one in `http://` does not.
    fn is_colon(&self, is_in_brackets: bool) -> bool {
        match self.rest()[1..].chars().next() {
            None | Some(' ' | '\t' | '\r' | '\n') => true,
            Some(next) => is_in_brackets && ",[]{}".contains(next),
        }
    }

    /// Whether a word without quotes can begin here.
    fn is_word(&self, is_in_brackets: bool) -> bool {
        let mut letters = self.rest().chars();

        match letters.next() {
            None => false,

            // It begins a name of its own there, which nobody writes.
            Some('?') if is_in_brackets => false,

            Some('-' | '?' | ':') => letters.next().is_some_and(|next| {
                !next.is_whitespace() && !(is_in_brackets && ",[]{}".contains(next))
            }),

            Some(letter) => !letter.is_whitespace() && !",[]{}#&*!|>'\"%@`".contains(letter),
        }
    }

    /// Where the words on this line end.
    fn word_end(&self, is_in_brackets: bool) -> usize {
        let mut before = ' ';

        let end = self.rest().char_indices().find(|(index, letter)| {
            let here = self.from(self.at + index);

            let is_end = match letter {
                '\n' => true,
                '#' => *index > 0 && BLANKS.contains(&before),
                ':' => here.is_colon(is_in_brackets),
                _ => is_in_brackets && ",[]{}".contains(*letter),
            };

            before = *letter;
            is_end
        });

        let end = end.map_or(self.rest().len(), |(index, _)| index);

        self.at + self.rest()[..end].trim_end_matches([' ', '\t', '\r']).len()
    }

    /// A value that is no block: a text of any kind, a word, or something in brackets.
    fn single(&mut self, around: Option<usize>, deeper: usize) -> Result<Node, Wrong> {
        let start = self.at;

        let kind = match self.next() {
            Some('|' | '>') => {
                let (text, end) = self.long_text(around.map_or(1, |column| column + 1))?;

                self.at = end;

                // It has read to the end of its last line, so nothing can follow it there.
                return Ok(Node { span: start..end, kind: Kind::Text(text) });
            }

            Some('[' | '{') => self.brackets(deeper)?,
            Some('"' | '\'') => Kind::Text(self.quoted()?),
            _ => self.words(around, false)?,
        };

        Ok(Node { span: start..self.at, kind })
    }

    /// Words without quotes, which can go on in the next lines.
    fn words(&mut self, around: Option<usize>, is_in_brackets: bool) -> Result<Kind, Wrong> {
        if !self.is_word(is_in_brackets) {
            return Err(self.wrong(match self.next() {
                Some('&' | '*' | '!') => "anchors, aliases, and tags cannot be read",
                Some('?') => "a name has to be on one line with its colon",
                _ => "a value has to be here",
            }));
        }

        if is_in_brackets && self.next() == Some(':') {
            return Err(self.wrong("what begins with a colon has to be in quotes here"));
        }

        let start = self.at;
        let mut lines = vec![self.word_line(is_in_brackets)];

        loop {
            let rest = self.rest().trim_start_matches([' ', '\t', '\r']);

            if !rest.starts_with('\n') {
                break;
            }

            let mut next = self.from(self.text.len() - rest.len() + 1);
            let mut empty = 0;

            loop {
                next.skip_blanks();

                match next.rest().trim_start_matches('\r') {
                    line if line.starts_with('\n') => {
                        empty += 1;
                        next.at = self.text.len() - line.len() + 1;
                    }

                    _ => break,
                }
            }

            let is_further = is_in_brackets || around.is_none_or(|column| next.column() > column);
            let is_end = next.next().is_none_or(|letter| letter == '#')
                || (is_in_brackets && next.next().is_some_and(|letter| ",[]{}".contains(letter)));

            if is_end || !is_further || next.is_mark("---") || next.is_mark("...") {
                break;
            }

            self.at = next.at;
            lines.extend(std::iter::repeat_n("", empty));
            lines.push(self.word_line(is_in_brackets));
        }

        if self.rest().trim_start_matches(BLANKS).starts_with(':') {
            return Err(self.wrong("a name cannot stand inside of a value without quotes"));
        }

        // A day and its time can be on two lines.
        let word = together(&lines);

        if is_readable(&word) {
            Ok(meaning(&word))
        } else {
            Err(Wrong { at: start, what: UNREADABLE })
        }
    }

    fn word_line(&mut self, is_in_brackets: bool) -> &'t str {
        let start = self.at;

        self.at = self.word_end(is_in_brackets);

        &self.text[start..self.at]
    }

    fn quoted(&mut self) -> Result<String, Wrong> {
        let start = self.at;
        let is_double = self.next() == Some('"');
        let mut text = String::new();

        // Blanks at the end of a line go away, but not the ones that somebody wrote as `\t`.
        let mut kept = 0;

        self.at += 1;

        loop {
            let Some(letter) = self.next() else {
                self.at = start;
                return Err(self.wrong("this text has no end"));
            };

            self.at += letter.len_utf8();

            match letter {
                '"' if is_double => return Ok(text),

                '\'' if !is_double => {
                    if self.next() != Some('\'') {
                        return Ok(text);
                    }

                    self.at += 1;
                    text.push('\'');
                }

                '\\' if is_double => {
                    self.escaped(&mut text)?;
                    kept = text.len();
                }

                '\n' => {
                    let end = text[kept..].trim_end_matches([' ', '\t', '\r']).len();

                    text.truncate(kept + end);

                    let empty = self.empty_lines();

                    text.push_str(&if empty == 0 { " ".to_owned() } else { "\n".repeat(empty) });

                    kept = text.len();
                }

                letter => text.push(letter),
            }
        }
    }

    /// Goes to the first letter of the next line that has one, and counts the lines before it.
    fn empty_lines(&mut self) -> usize {
        let mut empty = 0;

        loop {
            self.skip_blanks();

            let line = self.rest();
            let line = line.strip_prefix('\r').unwrap_or(line);

            if !line.starts_with('\n') {
                return empty;
            }

            self.at = self.text.len() - line.len() + 1;
            empty += 1;
        }
    }

    fn escaped(&mut self, text: &mut String) -> Result<(), Wrong> {
        let place = self.at - 1;

        let unknown = Wrong { at: place, what: "YAML does not know what stands behind this `\\`" };

        let Some(letter) = self.next() else { return Err(unknown) };

        self.at += letter.len_utf8();

        let digits = match letter {
            'x' => 2,
            'u' => 4,
            'U' => 8,

            // The text goes on in the next line without a blank.
            '\r' | '\n' => {
                if letter == '\r' {
                    self.at += usize::from(self.next() == Some('\n'));
                }

                let empty = self.empty_lines();

                text.push_str(&"\n".repeat(empty));
                return Ok(());
            }

            letter => {
                text.push(match letter {
                    '0' => '\0',
                    'a' => '\u{7}',
                    'b' => '\u{8}',
                    't' | '\t' => '\t',
                    'n' => '\n',
                    'v' => '\u{b}',
                    'f' => '\u{c}',
                    'r' => '\r',
                    'e' => '\u{1b}',
                    ' ' | '"' | '/' | '\\' => letter,
                    'N' => '\u{85}',
                    '_' => '\u{a0}',
                    'L' => '\u{2028}',
                    'P' => '\u{2029}',
                    _ => return Err(unknown),
                });

                return Ok(());
            }
        };

        let code = self
            .rest()
            .get(..digits)
            .filter(|code| code.bytes().all(|byte| byte.is_ascii_hexdigit()));

        let letter = code
            .and_then(|code| u32::from_str_radix(code, 16).ok())
            .and_then(char::from_u32)
            .ok_or(unknown)?;

        self.at += digits;
        text.push(letter);

        Ok(())
    }

    /// The text behind a `|` or a `>`, and where it ends.
    fn long_text(&mut self, least: usize) -> Result<(String, usize), Wrong> {
        let is_folded = self.next() == Some('>');
        let mut width = None;
        let mut chomp = ' ';

        self.at += 1;

        while let Some(letter) = self.next() {
            match letter {
                '+' | '-' if chomp == ' ' => chomp = letter,

                '1'..='9' if width.is_none() => {
                    width = letter.to_digit(10).map(|digit| digit as usize);
                }

                _ => break,
            }

            self.at += 1;
        }

        let head = self.at;

        self.end_of_value()?;

        let Some(line_end) = self.rest().find('\n') else { return Ok((String::new(), head)) };

        let first = self.at + line_end + 1;
        let spaces = |line: &str| line.len() - line.trim_start_matches(' ').len();
        let bare = |line: &'t str| line.trim_end_matches('\n').trim_end_matches('\r');

        let mut lines = self.text[first..].split_inclusive('\n').map(bare);
        let mut width = width.map(|digit| least.saturating_sub(1) + digit);

        if width.is_none() {
            width = lines.find(|line| !line.trim_matches(' ').is_empty()).map(spaces);
        }

        let width = width.unwrap_or(least).max(least);

        let begins = self.text[first..].split_inclusive('\n').map(bare);
        let mut empty = begins.take_while(|line| line.trim_matches(' ').is_empty());

        if empty.any(|line| line.len() > width) {
            return Err(
                self.wrong("the empty lines of this text are further in than its first line")
            );
        }

        let mut found: Vec<&str> = Vec::new();
        let mut filled = 0;
        let mut ends = vec![head];
        let mut at = first;

        for line in self.text[first..].split_inclusive('\n') {
            let is_empty = bare(line).trim_matches(' ').is_empty();

            if !is_empty && spaces(line) < width {
                break;
            }

            found.push(bare(line).get(width..).unwrap_or_default());

            // Its end is not of the text yet, so what stands behind it begins on the next line.
            ends.push(at + bare(line).len());
            at += line.len();

            if !found[found.len() - 1].is_empty() {
                filled = found.len();
            }
        }

        let is_closed = self.text[..at].ends_with('\n') || filled < found.len();
        let (body, empty) = found.split_at(filled);

        let mut text = if is_folded { folded(body) } else { body.join("\n") };

        if filled > 0 && chomp != '-' && is_closed {
            text.push('\n');
        }

        if chomp == '+' {
            text.push_str(&"\n".repeat(empty.len()));
        }

        Ok((text, ends[if chomp == '+' { found.len() } else { filled }]))
    }

    fn brackets(&mut self, deeper: usize) -> Result<Kind, Wrong> {
        let Some(deeper) = deeper.checked_sub(1) else {
            return Err(self.wrong("too many values are inside of each other"));
        };

        let is_map = self.next() == Some('{');
        let close = if is_map { '}' } else { ']' };

        let mut names = Names::default();
        let mut parts: Vec<Part> = Vec::new();

        self.at += 1;

        loop {
            self.skip(true)?;

            if self.next() == Some(close) {
                self.at += 1;

                return Ok(if is_map {
                    Kind::Map(Layout::Brackets, parts)
                } else {
                    Kind::List(Layout::Brackets, parts)
                });
            }

            if parts.last().is_some_and(|part| part.comma.is_none()) {
                return Err(self.wrong("a comma or the end has to be here"));
            }

            let start = self.at;

            let (key, is_text) = if is_map {
                let Some(Name { key, is_text, end }) = self.name(true)? else {
                    return Err(self.wrong("a name with a colon has to be here"));
                };

                names.add(&key, is_text).map_err(|what| self.wrong(what))?;

                self.at = end;
                (key, is_text)
            } else {
                (String::new(), true)
            };

            let head = start..self.at;
            let value = self.in_brackets(is_map, deeper)?;

            self.at = value.span.end;
            self.skip(true)?;

            let comma = (self.next() == Some(',')).then_some(self.at);

            self.at += usize::from(comma.is_some());
            parts.push(Part { key, is_text, head, value, comma });
        }
    }

    fn in_brackets(&mut self, is_map: bool, deeper: usize) -> Result<Node, Wrong> {
        let empty = self.at;

        self.skip(true)?;

        let start = self.at;

        let kind = match self.next() {
            Some(',' | '}') if is_map => return Ok(Node { span: empty..empty, kind: meaning("") }),
            Some('[' | '{') => self.brackets(deeper)?,
            Some('"' | '\'') => Kind::Text(self.quoted()?),
            _ => self.words(None, true)?,
        };

        Ok(Node { span: start..self.at, kind })
    }
}

/// One text from its lines, where an empty one stands for the end of a line.
fn together(lines: &[&str]) -> String {
    let mut text = String::new();
    let mut empty = 0;

    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            empty += 1;
            continue;
        }

        let ends = "\n".repeat(empty);
        let between = if empty == 0 { " " } else { &ends };

        text.push_str(if index == 0 { "" } else { between });

        text.push_str(line);
        empty = 0;
    }

    text
}

/// The lines behind a `>`. One that is further in keeps its end, and so does the one before it.
fn folded(lines: &[&str]) -> String {
    let mut text = String::new();
    let mut before: Option<&str> = None;
    let mut empty = 0;

    for line in lines {
        if line.is_empty() {
            empty += 1;
            continue;
        }

        let is_further = |line: &str| line.starts_with(BLANKS);

        let ends = match before {
            None => empty,
            Some(before) if is_further(before) || is_further(line) => empty + 1,
            Some(_) => empty,
        };

        text.push_str(&if ends == 0 && before.is_some() {
            " ".to_owned()
        } else {
            "\n".repeat(ends)
        });

        text.push_str(line);

        before = Some(line);
        empty = 0;
    }

    text
}
