//! Checks what a plugin answers, before anything is done with it.

use std::collections::{HashMap, HashSet};

use crate::commands::looks_secret;
use crate::describe::{Description, Limits, OptionType};
use crate::names::{Together, is_hidden, is_inside, is_name, is_variable, record_in};
use crate::protocol::{Export, Format, Hiding, Lock, Output, Scope};
use crate::setup::{Block, Part, Value};
use crate::verify::{PERMISSIONS, verify_found};

/// The fields of each kind of block. The checker gives them their types.
pub const FIELDS: [(&str, &[&str]); 7] = [
    (
        "agent",
        &[
            "targets",
            "description",
            "instructions",
            "model",
            "tools",
            "skills",
            "mcp",
            "hooks",
            "agents",
        ],
    ),
    (
        "setup",
        &[
            "targets",
            "instructions",
            "model",
            "tools",
            "skills",
            "mcp",
            "hooks",
            "agents",
            "channels",
            "schedules",
            "memory",
        ],
    ),
    ("skill", &["description", "instructions", "files"]),
    ("hook", &["on", "run", "tools", "timeout"]),
    ("mcp", &["run", "environment", "url", "headers"]),
    ("channel", &["platform", "token", "people", "groups", "mention"]),
    ("schedule", &["cron", "instructions", "timezone", "channels", "to"]),
];

/// The fields of `allow`, `confirm`, and `deny`.
pub const PERMISSION_FIELDS: [&str; 4] = ["read", "write", "run", "connect"];

/// How many mistakes are told. A broken plugin makes the same one again and again.
const MOST_TOLD: usize = 20;

/// How many places, features, options, or words a description can have. Real ones have a few dozen, and
/// everything else is compared with them.
const MOST_OF_EACH: usize = 200;

/// How many characters a line can have that people read.
const LONGEST_LINE: usize = 200;

/// The words of the language, which no target can have for a name.
pub const KEYWORDS: [&str; 26] = [
    "and", "as", "break", "const", "continue", "else", "enum", "false", "fn", "for", "if", "in",
    "match", "none", "not", "or", "parallel", "pub", "record", "return", "to", "true", "use",
    "var", "while", "with",
];

impl Description {
    /// What is wrong with it, for whoever writes the plugin.
    pub fn mistakes(&self) -> Vec<String> {
        let mut found = Vec::new();

        let words = self.features.iter().filter_map(|feature| feature.words.as_ref());

        let choices = self.options.iter().filter_map(|option| match &option.takes {
            OptionType::Choice(choices) => Some(choices),
            _ => None,
        });

        for (what, count) in [
            ("features", self.features.len()),
            ("options", self.options.len()),
            ("places", self.places.len()),
            ("places to read", self.reads.len()),
            ("files that hide others", self.hiding.len()),
            ("locks", self.locks.len()),
            ("words for one feature", words.clone().map(Vec::len).max().unwrap_or_default()),
            ("choices for one option", choices.clone().map(Vec::len).max().unwrap_or_default()),
        ] {
            if count > MOST_OF_EACH {
                return vec![format!("it has {count} {what}, and {MOST_OF_EACH} is the most")];
            }
        }

        if !words.chain(choices).flatten().all(|word| is_line(word)) {
            found.push("each word and each choice needs one short line".to_owned());
        }

        if !is_word(&self.name) || is_taken(&self.name) {
            found.push(format!("the name {:?} is not free for a target", self.name));
        }

        if !is_line(&self.title) || !is_line(&self.version) {
            found.push("the title and the version need one short line each".to_owned());
        }

        let mut seen = HashSet::new();

        for feature in &self.features {
            // Where a setup goes is for Keela alone.
            let is_known = feature.field != "targets"
                && fields_of(&feature.of).is_some_and(|known| known.contains(&&*feature.field));

            if !is_known {
                found.push(format!("{:?} has no field {:?}", feature.of, feature.field));
            }

            if !seen.insert((&feature.of, &feature.field)) {
                found.push(format!("`{}.{}` is there twice", feature.of, feature.field));
            }
        }

        // One without the other lets more people in, or sends an answer to somebody whom nobody named.
        for (of, field, needed) in [
            ("channel", "groups", "mention"),
            ("schedule", "channels", "to"),
            ("schedule", "to", "channels"),
        ] {
            if self.feature(of, field).is_some() && self.feature(of, needed).is_none() {
                found.push(format!("`{of}.{field}` needs `{of}.{needed}`, too"));
            }
        }

        let mut seen = HashSet::new();

        for option in &self.options {
            let what = format!("the option {:?} of {:?}", option.name, option.of);

            if fields_of(&option.of).is_none_or(|_| option.of.contains('.'))
                || !is_word(&option.name)
            {
                found.push(format!("{what} has a name or a kind that cannot be written"));
            }

            if !seen.insert((&option.of, &option.name)) {
                found.push(format!("{what} is there twice"));
            }

            if !is_line(&option.note) {
                found.push(format!("{what} needs a note of one short line"));
            }

            if let Some(example) = &option.example {
                if !matches!(option.takes, OptionType::Text | OptionType::TextList) {
                    found.push(format!(
                        "{what} has an example, and only one with texts can have that"
                    ));
                } else if !is_line(example) || looks_secret(example) {
                    found.push(format!("{what} needs an example of one short line, and no secret"));
                }
            }

            if matches!(&option.takes, OptionType::Choice(choices) if choices.is_empty()) {
                found.push(format!("{what} has nothing to choose from"));
            }

            if let Some(Limits::Words(words)) = &option.limits {
                let can_be = |word: &String| match &option.takes {
                    OptionType::Bool => matches!(word.as_str(), "true" | "false"),
                    OptionType::Choice(choices) => choices.contains(word),
                    OptionType::Text | OptionType::TextList => is_line(word) && !word.contains(' '),
                    OptionType::Int | OptionType::TextMap => false,
                };

                if words.is_empty() || !words.iter().all(can_be) {
                    found.push(format!("{what} has a limit that is none of its values"));
                }
            }
        }

        if self.places.is_empty() {
            found.push("it has no places, so nothing can be written for it".to_owned());
        }

        for place in self.places.iter().chain(&self.reads) {
            let one = place.pattern().map(|pattern| pattern.path("a"));
            let path = one.as_deref().unwrap_or(&place.path);

            if !is_inside(path.strip_suffix('/').unwrap_or(path)) {
                found.push(format!("the place {:?} is no path inside of its folder", place.path));
            }
        }

        let mut seen = HashSet::new();

        for Hiding { scope, path, hides, why } in &self.hiding {
            if [path, hides, why].into_iter().any(|text| looks_secret(text)) {
                found.push("a file that hides another one has something like a secret".to_owned());
                continue;
            }

            let what = format!("{path:?}, which hides {hides:?},");

            if !is_inside(path) || path.eq_ignore_ascii_case(hides) {
                found.push(format!("{what} is no other file inside of its folder"));
            }

            let is_ours = |path: &str| self.owns(*scope, path);

            if !is_inside(hides) || !(is_ours(hides) || is_ours(path)) {
                found.push(format!("{what} has nothing to do with a place of this target"));
            }

            if !is_line(why) {
                found.push(format!("{what} needs one short line for why"));
            }

            if !seen.insert((scope, path, hides)) {
                found.push(format!("{what} is there twice"));
            }
        }

        let mut seen = HashSet::new();

        for Lock { scope, path, lock } in &self.locks {
            if looks_secret(path) || looks_secret(lock) {
                found.push("a lock has something like a secret".to_owned());
                continue;
            }

            let what = format!("{lock:?}, the lock of {path:?},");

            if !is_inside(lock) {
                found.push(format!("{what} is no file inside of its folder"));
            }

            let is_path = |one: &Lock| one.scope == *scope && one.path.eq_ignore_ascii_case(lock);

            if self.locks.iter().any(is_path) {
                found.push(format!("{what} is a file that a setup writes"));
            }

            if !is_inside(path) || !self.owns(*scope, path) {
                found.push(format!("{what} is for nothing in a place of this target"));
            }

            if !seen.insert((scope, path)) {
                found.push(format!("{path:?} has two locks"));
            }
        }

        found.extend(self.mistake_in_programs());
        found.extend(self.mistakes_in_takes());
        found.extend(self.mistakes_in_install());
        found.extend(self.mistakes_in_machine());

        found.truncate(MOST_TOLD);
        found
    }

    /// Whether a file is in one of the places that belong to the target.
    pub fn owns(&self, scope: Scope, path: &str) -> bool {
        self.places.iter().any(|place| place.scope == scope && place.holds(path))
    }

    /// What is wrong with files and entries that the plugin proposes.
    pub fn mistakes_in(&self, scope: Scope, outputs: &[Output]) -> Vec<String> {
        let mut found = Vec::new();
        let mut ways: HashMap<&str, Way> = HashMap::new();
        let mut items = HashSet::new();

        let together = Together::new(outputs.iter().map(Output::path));
        let joined: Vec<_> = outputs.iter().map(joined_key).collect();
        let keys = Keys::new(outputs, &joined);

        for (output, key) in outputs.iter().zip(&joined) {
            if found.len() >= MOST_TOLD {
                break;
            }

            let path = output.path();
            let way = way_of(output);

            if !is_inside(path) || !self.owns(scope, path) {
                found.push(format!("{path:?} is in no place of this target"));
            }

            if self
                .locks
                .iter()
                .any(|one| one.scope == scope && one.lock.eq_ignore_ascii_case(path))
            {
                found.push(format!(
                    "{path:?} is a lock, and Keela cannot hold one that it replaces"
                ));
            }

            if let Some(other) = together.clash(path) {
                found.push(format!("{path:?} and {other:?} cannot both be there"));
            }

            match ways.insert(path, way) {
                Some(before) if before != way => {
                    found.push(format!("{path:?} is written in two ways"));
                }

                Some(Way::File | Way::Section) => {
                    found.push(format!("{path:?} is written more than once"));
                }

                _ => {}
            }

            match output {
                Output::File { .. } => {}

                Output::Section { text, .. } => {
                    if !path.ends_with(".md") {
                        found.push(format!("{path:?} is no Markdown, so it has no sections"));
                    }

                    if text.contains(SECTION_MARK) {
                        found.push(format!("the section of {path:?} has a mark of Keela in it"));
                    }
                }

                Output::Entry { key: at, value, .. } | Output::Item { key: at, value, .. } => {
                    let Some(key) = key else {
                        found.push(format!("an entry of {path:?} has a key that cannot be used"));
                        continue;
                    };

                    let is_repeated = matches!(output, Output::Item { .. })
                        && !items.insert((path, key, serde_json::to_string(value).ok()));

                    if keys.is_shared(path, key) || is_repeated {
                        found.push(format!("{at:?} in {path:?} is written more than once"));
                    }

                    let is_env = matches!(way_of(output), Way::Entries(Format::Env));

                    let is_variable = matches!(output, Output::Entry { .. })
                        && matches!(&at[..], [name] if is_variable(name))
                        && !matches!(value, Value::List(_) | Value::Map(_));

                    if !is_way_to_record(output, at) {
                        found.push(format!(
                            "{at:?} in {path:?} is no way to a record: `[id=NAME]` stands between the list and \
                             a field other than `id`, in a `json` file"
                        ));
                    }

                    if is_env && !is_variable {
                        found.push(format!("{at:?} in {path:?} is no variable with one value"));
                    }

                    if !is_plain(value, DEEPEST) {
                        found.push(format!("{at:?} in {path:?} has a value that no file has"));
                    }
                }
            }
        }

        found
    }

    /// What is wrong with blocks that the plugin made from files.
    pub fn mistakes_in_export(&self, export: &Export) -> Vec<String> {
        let mut found = Vec::new();

        for block in &export.blocks {
            if found.len() >= MOST_TOLD {
                break;
            }

            if fields_of(&block.kind).is_none() || block.kind.contains('.') {
                found.push(format!("{:?} is no kind of block", block.kind));
            } else {
                self.look_into(block, DEEPEST, &mut found);
            }
        }

        for left in &export.left {
            // The path of a file can be long, and nobody would hear of it otherwise.
            let is_path = !left.what.trim().is_empty() && !left.what.contains(is_hidden);

            if !is_path || !is_line(&left.why) {
                found.push(
                    "what is left out needs one line for what, and a short one for why".to_owned(),
                );
            }
        }

        // What follows expects blocks that are at least well formed.
        if found.is_empty() {
            let mistakes = verify_found(&export.blocks, self, MOST_TOLD).mistakes;

            found.extend(mistakes.into_iter().map(|mistake| mistake.message));
        }

        found.truncate(MOST_TOLD);
        found
    }

    /// Looks at the form of a block. Its types stay with the checker, which reads what becomes of it.
    fn look_into(&self, block: &Block, deeper: usize, found: &mut Vec<String>) {
        let Block { kind, name, .. } = block;

        let Some(deeper) = deeper.checked_sub(1) else {
            found.push("blocks are too deep inside of each other".to_owned());
            return;
        };

        // Every other error repeats the name.
        if !is_name(name) {
            found.push(format!("a block of the kind {kind:?} has a name that no block can have"));
            return;
        }

        let known = fields_of(kind).unwrap_or_default();
        let mut seen = HashSet::new();

        for field in &block.fields {
            if found.len() >= MOST_TOLD {
                return;
            }

            if !seen.insert(&field.name) {
                found.push(format!("{:?} is there twice in {name:?}", field.name));
            }

            // Only a person can say that a target may leave something out.
            if field.is_optional {
                found.push(format!("{:?} in {name:?} is optional", field.name));
            }

            let is_sound = match &field.value {
                Value::Block(inner) => {
                    inner.kind == field.name && self.is_part_of(kind, inner, deeper)
                }

                _ if field.name == "targets" || !known.contains(&&*field.name) => {
                    found.push(format!("{:?} cannot be in {name:?}", field.name));
                    continue;
                }

                Value::List(items) => {
                    let (blocks, others): (Vec<_>, Vec<_>) =
                        items.iter().partition(|item| matches!(item, Value::Block(_)));

                    for inner in blocks.iter().filter_map(|item| item.as_block()) {
                        if found.len() >= MOST_TOLD {
                            return;
                        }

                        self.look_into(inner, deeper, found);
                    }

                    let is_kind = |item: &&Value| {
                        let kind = kind_in(&field.name);

                        fields_of(kind).is_some()
                            && item.as_block().is_some_and(|inner| inner.kind == kind)
                    };

                    blocks.iter().all(is_kind)
                        && others.iter().all(|item| is_plain(item, deeper) && !has_secret(item))
                }

                // Only a channel and a server get secrets.
                value if kind == "channel" && field.name == "token" => is_plain(value, deeper),

                Value::Map(_) if matches!(&*field.name, "environment" | "headers") => {
                    is_plain(&field.value, deeper)
                }

                value if measured(value).is_some_and(is_decimal) => true,
                value => is_plain(value, deeper) && !has_secret(value),
            };

            if !is_sound {
                found
                    .push(format!("{:?} in {name:?} has a value that cannot be there", field.name));
            }
        }
    }

    /// Whether a block without a name fits into another one: a permission, or what is only for this target.
    fn is_part_of(&self, kind: &str, inner: &Block, deeper: usize) -> bool {
        let is_own = inner.kind == self.name;

        let known: Vec<_> = if is_own {
            self.options_of(kind).map(|option| option.name.as_str()).collect()
        } else {
            fields_of(&format!("{kind}.{}", inner.kind)).unwrap_or_default().to_vec()
        };

        let mut seen = HashSet::new();

        !known.is_empty()
            && inner.name.is_empty()
            && inner.fields.iter().all(|field| {
                known.contains(&&*field.name)
                    && seen.insert(&field.name)
                    && !field.is_optional
                    && is_plain(&field.value, deeper)
                    && (is_own || !has_secret(&field.value))
            })
    }
}

/// Begins each mark that Keela puts around a section.
pub const SECTION_MARK: &str = "<!-- keela";

/// How a file is changed. Two of them in one file would get in the way of each other.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    File,
    Section,
    Entries(Format),
}

fn way_of(output: &Output) -> Way {
    match output {
        Output::File { .. } => Way::File,
        Output::Section { .. } => Way::Section,
        Output::Entry { format, .. } | Output::Item { format, .. } => Way::Entries(*format),
    }
}

/// The fields of a kind of block, or of a permission such as `agent.allow`.
fn fields_of(of: &str) -> Option<&'static [&'static str]> {
    if let Some((kind, permission)) = of.split_once('.') {
        let is_known = matches!(kind, "agent" | "setup")
            && PERMISSIONS.iter().any(|(name, _)| *name == permission);

        return is_known.then_some(&PERMISSION_FIELDS);
    }

    FIELDS.iter().find(|(kind, _)| *kind == of).map(|(_, fields)| *fields)
}

/// The kind of the blocks that a field lists.
fn kind_in(field: &str) -> &str {
    match field {
        "agents" | "skills" | "hooks" | "channels" | "schedules" => &field[..field.len() - 1],
        _ => field,
    }
}

/// The keys of all entries in each file, in order.
struct Keys<'o>(HashMap<&'o str, Vec<&'o str>>);

impl<'o> Keys<'o> {
    fn new(outputs: &'o [Output], joined: &'o [Option<String>]) -> Self {
        let mut keys: HashMap<_, Vec<_>> = HashMap::new();
        let mut lists = HashSet::new();

        for (output, key) in outputs.iter().zip(joined) {
            let Some(key) = key else {
                continue;
            };

            // Many items can go into one list.
            if matches!(output, Output::Entry { .. }) || lists.insert((output.path(), key)) {
                keys.entry(output.path()).or_default().push(key.as_str());
            }
        }

        for keys in keys.values_mut() {
            keys.sort_unstable();
        }

        Self(keys)
    }

    /// Whether a key is there twice, or another one leads further into the same entry.
    fn is_shared(&self, path: &str, key: &str) -> bool {
        let keys = self.0.get(path).map_or(&[][..], Vec::as_slice);
        let inside = format!("{key}{BETWEEN}");
        let from = |wanted: &str| keys.partition_point(|other| *other < wanted);

        keys.get(from(key) + 1).is_some_and(|next| *next == key)
            || keys.get(from(&inside)).is_some_and(|next| next.starts_with(&inside))
    }
}

/// How many lists and maps can be inside of each other, and how many names a key can have.
pub const DEEPEST: usize = 50;

/// Stands between the names of a key while it is compared.
const BETWEEN: char = '\u{1}';

fn joined_key(output: &Output) -> Option<String> {
    let (Output::Entry { key, .. } | Output::Item { key, .. }) = output else {
        return None;
    };

    let is_name = |name: &String| !name.is_empty() && !name.contains(char::is_control);

    let is_key = !key.is_empty() && key.len() <= DEEPEST && key.iter().all(is_name);

    is_key.then(|| key.join(&BETWEEN.to_string()))
}

/// Whether each part of a key that names a record has a list before it and a field behind it. The `id` comes with the
/// record.
fn is_way_to_record(output: &Output, key: &[String]) -> bool {
    let is_json = matches!(way_of(output), Way::Entries(Format::Json));

    let mut steps = key.iter().enumerate().filter(|(_, part)| part.starts_with("[id="));

    steps.all(|(index, part)| {
        let is_field = |next: &String| next != "id" && !next.starts_with("[id=");

        is_json
            && index > 0
            && record_in(part).is_some()
            && key.get(index + 1).is_some_and(is_field)
    })
}

/// Whether a value of an entry can stand in a file.
fn is_plain(value: &Value, deeper: usize) -> bool {
    let Some(deeper) = deeper.checked_sub(1) else {
        return false;
    };

    match value {
        Value::Bool(_) | Value::Int(_) | Value::Text(_) => true,

        Value::Decimal(digits) => is_decimal(digits),
        Value::Secret(parts) => parts.iter().all(is_part),
        Value::List(items) => items.iter().all(|item| is_plain(item, deeper)),

        Value::Map(entries) => {
            let mut seen = HashSet::new();

            entries.iter().all(|(key, value)| seen.insert(key) && is_plain(value, deeper))
        }

        _ => false,
    }
}

/// More than any number in Keela has.
const MOST_DIGITS: usize = 30;

/// Whether every format takes these digits, as in `-0.5`.
fn is_decimal(digits: &str) -> bool {
    let digits = digits.strip_prefix('-').unwrap_or(digits);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));

    let is_number = |text: &str| {
        (1..=MOST_DIGITS).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
    };

    is_number(whole) && is_number(part) && (whole == "0" || !whole.starts_with('0'))
}

fn has_secret(value: &Value) -> bool {
    match value {
        Value::Secret(_) => true,
        Value::List(items) => items.iter().any(has_secret),
        Value::Map(entries) => entries.iter().any(|(_, value)| has_secret(value)),
        _ => false,
    }
}

/// The digits of a value that only blocks have, and no file.
fn measured(value: &Value) -> Option<&str> {
    match value {
        Value::Duration(digits) | Value::Tokens(digits) => Some(digits),
        Value::Usd(digits) | Value::Eur(digits) | Value::Gbp(digits) => Some(digits),
        _ => None,
    }
}

fn is_part(part: &Part) -> bool {
    match part {
        Part::Text(_) => true,
        Part::Secret(name) => is_variable(name),
    }
}

/// Whether somebody can write this in a program, as in `my_agent`.
fn is_word(name: &str) -> bool {
    is_name(name)
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Whether something else in a block has this name already.
fn is_taken(name: &str) -> bool {
    KEYWORDS.contains(&name)
        || FIELDS.iter().any(|(kind, fields)| *kind == name || fields.contains(&name))
        || PERMISSIONS.iter().any(|(permission, _)| *permission == name)
}

pub(crate) fn is_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(is_hidden) && text.chars().nth(LONGEST_LINE).is_none()
}
