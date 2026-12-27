//! Writes blocks as Keela source, so that somebody can read, change, and share them.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

use crate::answers::KEYWORDS;
use crate::names::{is_hidden, name_for};
use crate::setup::{Block, Field, Part, Value};
use crate::verify::is_permission;

/// The source for a setup, not yet laid out. Each block goes to `target`. `is_taken` says which names
/// mean something else already.
///
/// The blocks have to be sound: an export that breaks a rule gives a source that breaks it too.
pub fn source(blocks: &[Block], target: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut writer = Writer {
        target,
        offered: blocks.iter().map(key).collect(),
        names: BTreeMap::new(),
        used: HashSet::new(),
        items: Vec::new(),
    };

    for block in blocks {
        writer.name(block, &is_taken);
    }

    for block in blocks {
        writer.item(block);
    }

    writer.items.join("\n")
}

/// Whether the blocks of a source say what they said before, whichever targets they name. A text that
/// means something in the language could have become more than a text.
pub fn is_faithful(before: &[Block], after: &[Block]) -> bool {
    let (before, after): (Vec<_>, Vec<_>) =
        (before.iter().map(meaning).collect(), after.iter().map(meaning).collect());

    let has = |all: &[Block], one: &Block| all.iter().any(|other| one.is_same(other));

    before.iter().all(|block| has(&after, block)) && after.iter().all(|block| has(&before, block))
}

/// A block without what can differ in two that say the same.
fn meaning(block: &Block) -> Block {
    fn of(value: &Value) -> Value {
        // An amount of 2.50 is one of 2.5.
        let short = |digits: &String| {
            if !digits.contains(|c: char| ('1'..='9').contains(&c)) {
                "0".to_owned()
            } else if digits.contains('.') {
                digits.trim_end_matches('0').trim_end_matches('.').to_owned()
            } else {
                digits.clone()
            }
        };

        match value {
            Value::Decimal(digits) => Value::Decimal(short(digits)),
            Value::Duration(digits) => Value::Duration(short(digits)),
            Value::Tokens(digits) => Value::Tokens(short(digits)),
            Value::Usd(digits) => Value::Usd(short(digits)),
            Value::Eur(digits) => Value::Eur(short(digits)),
            Value::Gbp(digits) => Value::Gbp(short(digits)),
            Value::List(items) => Value::List(items.iter().map(of).collect()),
            Value::Block(block) => Value::Block(meaning(block)),

            Value::Map(entries) => {
                let mut entries: Vec<_> =
                    entries.iter().map(|(key, value)| (key.clone(), of(value))).collect();

                entries.sort_by(|(one, _), (other, _)| one.cmp(other));

                Value::Map(entries)
            }

            Value::Secret(parts) => joined(parts),
            value => value.clone(),
        }
    }

    let fields = block.fields.iter().filter(|field| field.name != "targets");
    let fields = fields.map(|field| Field { value: of(&field.value), ..field.clone() });

    Block { fields: fields.collect(), ..block.clone() }
}

/// A text with secrets in it, without the seams between its texts.
fn joined(parts: &[Part]) -> Value {
    let mut whole: Vec<Part> = Vec::with_capacity(parts.len());

    for part in parts {
        match (whole.last_mut(), part) {
            (_, Part::Text(text)) if text.is_empty() => {}
            (Some(Part::Text(before)), Part::Text(text)) => before.push_str(text),
            _ => whole.push(part.clone()),
        }
    }

    match whole.as_slice() {
        [] => Value::Text(String::new()),
        [Part::Text(text)] => Value::Text(text.clone()),
        _ => Value::Secret(whole),
    }
}

/// The kind and the name of a block. Large and small letters are one, as everywhere.
type Key = (String, String);

struct Writer<'t> {
    target: &'t str,
    /// What is there by itself, also when another block has it, too.
    offered: HashSet<Key>,
    /// What each block is called in the source.
    names: BTreeMap<Key, String>,
    used: HashSet<Key>,
    items: Vec<String>,
}

impl Writer<'_> {
    /// Finds a name for a block, and for each one inside of it.
    fn name(&mut self, block: &Block, is_taken: &impl Fn(&str) -> bool) {
        for inner in inner(block) {
            self.name(inner, is_taken);
        }

        if self.names.contains_key(&key(block)) {
            return;
        }

        let plain: String = block
            .name
            .chars()
            .map(|c| if c == '-' { '_' } else { c.to_ascii_lowercase() })
            .collect();

        // A name begins with a letter.
        let plain = if plain.starts_with(|first: char| first.is_ascii_lowercase()) {
            plain
        } else {
            format!("{}_{plain}", block.kind)
        };

        let is_free = |name: &String| {
            !KEYWORDS.contains(&name.as_str())
                && !is_taken(name)
                && !self.names.values().any(|other| other == name)
        };

        let others = (2..).map(|number| format!("{plain}_{}_{number}", block.kind));

        let mut names =
            [plain.clone(), format!("{plain}_{}", block.kind)].into_iter().chain(others);

        let name = names.find(is_free).expect("there is always another number");

        self.names.insert(key(block), name);
    }

    /// Writes a block after everything that it needs. One that many share is there once.
    fn item(&mut self, block: &Block) {
        for inner in inner(block) {
            self.item(inner);
        }

        if !self.used.insert(key(block)) {
            return;
        }

        let name = &self.names[&key(block)];
        let is_offered = self.offered.contains(&key(block));
        let public = if is_offered { "pub " } else { "" };

        let kind = &block.kind;

        let mut text = if name_for(kind, name) == block.name {
            format!("{public}{kind} {name} {{\n")
        } else {
            format!("{public}const {name} = {kind} {} {{\n", quoted(&block.name))
        };

        // Only these two can go somewhere by themselves.
        if is_offered && matches!(kind.as_str(), "agent" | "setup") {
            let _ = writeln!(text, "targets = [{}]", self.target);
        }

        self.fields(block, &mut text);

        text.push_str("}\n");
        self.items.push(text);
    }

    fn fields(&self, block: &Block, text: &mut String) {
        for field in block.fields.iter().filter(|field| field.name != "targets") {
            match &field.value {
                Value::Block(part) => {
                    let _ = writeln!(text, "{} {{", part.kind);

                    self.fields(part, text);
                    text.push_str("}\n");
                }

                value => {
                    let is_words = matches!(field.name.as_str(), "tools" | "on")
                        && matches!(block.kind.as_str(), "agent" | "setup" | "hook")
                        && !is_permission(&block.kind);

                    let _ = writeln!(text, "{} = {}", field.name, self.value(value, is_words));
                }
            }
        }
    }

    /// `is_words` is for a field that takes the words of the language and not a text.
    fn value(&self, value: &Value, is_words: bool) -> String {
        let measured = |number: &str, unit: &str| format!("{number}.{unit}");

        match value {
            Value::Bool(yes) => yes.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Decimal(digits) => digits.clone(),
            Value::Duration(number) => measured(number, "seconds"),
            Value::Tokens(number) => measured(number, "tokens"),
            Value::Usd(number) => measured(number, "usd"),
            Value::Eur(number) => measured(number, "eur"),
            Value::Gbp(number) => measured(number, "gbp"),
            Value::Text(word) if is_words => word.clone(),
            Value::Text(text) if text.contains('\n') => long(text),
            Value::Text(text) => quoted(text),

            Value::Secret(parts) => match parts.as_slice() {
                [Part::Secret(name)] => format!("secret({})", quoted(name)),

                parts => {
                    let parts = parts.iter().map(|part| match part {
                        Part::Text(text) => escaped(text),
                        Part::Secret(name) => format!("{{secret({})}}", quoted(name)),
                    });

                    format!("\"{}\"", parts.collect::<String>())
                }
            },

            Value::List(items) => {
                let items: Vec<_> = items.iter().map(|item| self.value(item, is_words)).collect();

                format!("[{}]", items.join(", "))
            }

            Value::Map(entries) => {
                let entries = entries.iter().map(|(key, value)| {
                    format!("{} = {}", quoted(key), self.value(value, is_words))
                });

                format!("{{{}}}", entries.collect::<Vec<_>>().join(", "))
            }

            Value::Block(block) => self.names[&key(block)].clone(),
        }
    }
}

fn key(block: &Block) -> Key {
    (block.kind.clone(), block.name.to_ascii_lowercase())
}

/// The blocks that a block lists.
fn inner(block: &Block) -> impl Iterator<Item = &Block> {
    block.fields.iter().flat_map(|field| block.listed(&field.name))
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

fn escaped(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());

    for letter in text.chars() {
        match letter {
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            '\r' => shown.push_str("\\r"),

            '"' | '\\' | '{' | '}' => {
                shown.push('\\');
                shown.push(letter);
            }

            // Nobody would see it, and it could make a line look like another one.
            letter if is_hidden(letter) => {
                let _ = write!(shown, "\\u{{{:x}}}", u32::from(letter));
            }

            letter => shown.push(letter),
        }
    }

    shown
}

/// A text of several lines, each on a line of its own.
fn long(text: &str) -> String {
    // Quotes read better as they are, and only three of them end the text.
    let line = |line: &str| escaped(line).replace("\\\"", "\"").replace("\"\"\"", "\\\"\\\"\\\"");
    let lines: Vec<_> = text.split('\n').map(line).collect();

    format!("\"\"\"\n{}\n\"\"\"", lines.join("\n"))
}
