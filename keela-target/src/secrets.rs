//! Keeps the secrets of a person out of what they share.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::mem::take;

use crate::protocol::Left;
use crate::setup::{Block, Part, Value};

/// Words that say how a header proves something, and are no secret themselves.
const SCHEMES: [&str; 3] = ["Bearer ", "Basic ", "Token "];

/// How keys of well-known services begin.
const BEGINNINGS: [&str; 21] = [
    "ghr_",
    "whsec_",
    "dop_v1_",
    "sk-",
    "sk_",
    "rk_",
    "pk_live_",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xapp-",
    "AKIA",
    "AIza",
    "npm_",
    "hf_",
    "eyJ",
];

/// Addresses that let everybody in who knows them.
const OPEN_ADDRESSES: [&str; 2] = ["hooks.slack.com/services/", "discord.com/api/webhooks/"];

/// How names end whose value is rarely for everybody, without `_` and `-`.
const TELLING: [&str; 14] = [
    "credentials",
    "token",
    "secret",
    "password",
    "passwd",
    "passphrase",
    "authorization",
    "apikey",
    "secretkey",
    "accesskey",
    "privatekey",
    "authkey",
    "signingkey",
    "encryptionkey",
];

/// The same for short words, which need a `_` or `-` before them or nothing.
const SHORT_TELLING: [&str; 2] = ["pass", "pwd"];

/// Names of keys that open nothing.
const OPEN_KEYS: [&str; 6] = ["public", "primary", "foreign", "cache", "sort", "partition"];

/// What a description has in the place of a value.
const DESCRIPTIONS: [&str; 8] = [
    "required",
    "optional",
    "undefined",
    "redacted",
    "disabled",
    "enabled",
    "argument",
    "parameter",
];

/// How code begins that reads a value from elsewhere.
const LOOKUPS: [&str; 5] = ["process.env", "os.", "env.", "config.", "settings."];

/// What stands in the place of a secret in an example.
const EXAMPLES: [&str; 5] = ["your", "example", "placeholder", "changeme", "xxxx"];

/// Shorter than any key, but longer than most words.
const SHORTEST: usize = 12;

/// How much of a value is looked at. More would take long in a text that is made for that.
const LONGEST: usize = 200;

/// No shorter value is worth a question.
const SHORTEST_NAMED: usize = 8;

/// From here on, a word of mixed letters and digits is most likely made by a machine.
const LONG: usize = 32;

/// What was hidden in an export.
#[derive(Default)]
pub struct Hidden {
    /// The value behind each name. It must never be shown.
    values: BTreeMap<String, String>,
    /// Those values that would be a secret in another text, too, and not only a word.
    private: BTreeSet<String>,
    /// Each name that somebody has to give a value for, also those that were there before.
    names: BTreeSet<String>,
}

/// A text that looks like a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suspect {
    /// Where it is, such as ``the `instructions` of the agent `reviewer` ``.
    pub place: String,
    pub why: &'static str,
}

impl Hidden {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// The name for a value. Two different values never share one.
    fn name(&mut self, wanted: &str, around: &str, value: &str) -> String {
        let whole = format!("{around}_{wanted}");
        let others = (2..).map(|number| format!("{whole}_{number}"));
        let mut names = [wanted.to_owned(), whole.clone()].into_iter().chain(others);

        let is_free = |name: &String| match self.values.get(name) {
            Some(other) => other == value,
            None => !self.names.contains(name),
        };

        let name = names.find(is_free).expect("there is always another number");

        if value.len() >= SHORTEST_NAMED && is_private(wanted, value) {
            self.private.insert(value.to_owned());
        }

        self.values.insert(name.clone(), value.to_owned());
        self.names.insert(name.clone());

        name
    }
}

/// Puts a name in the place of each value in an environment, in headers, or in a map that only
/// `target` knows, whatever it is: nobody can tell for sure that one is no secret.
pub fn hide(blocks: &mut [Block], target: &str) -> Hidden {
    let mut hidden = Hidden::default();

    // A name that is there already means something else than one that is made up.
    blocks.iter().for_each(|block| learn(block, &mut hidden.names));

    for block in blocks {
        hide_in(block, &constant(&block.name), target, &mut hidden);
    }

    hidden
}

fn learn(block: &Block, names: &mut BTreeSet<String>) {
    fn look(value: &Value, names: &mut BTreeSet<String>) {
        match value {
            Value::Secret(parts) => names.extend(parts.iter().filter_map(|part| match part {
                Part::Secret(name) => Some(name.clone()),
                Part::Text(_) => None,
            })),

            Value::List(items) => items.iter().for_each(|item| look(item, names)),
            Value::Map(entries) => entries.iter().for_each(|(_, value)| look(value, names)),
            Value::Block(block) => learn(block, names),

            _ => {}
        }
    }

    block.fields.iter().for_each(|field| look(&field.value, names));
}

/// `around` is the name of the block, or of the one that has it when it has none.
fn hide_in(block: &mut Block, around: &str, target: &str, hidden: &mut Hidden) {
    let is_option = block.kind == target;

    for field in &mut block.fields {
        let is_header = field.name == "headers";

        if block.kind == "channel" && field.name == "token" {
            let wanted = format!("{around}_TOKEN");

            hide_value(&mut field.value, false, |text| hidden.name(&wanted, around, text));
            continue;
        }

        match &mut field.value {
            Value::Map(entries) if is_header || is_option || field.name == "environment" => {
                for (key, value) in entries {
                    // Many servers have a header with the same name.
                    let wanted = constant(key);
                    let wanted = if is_header { format!("{around}_{wanted}") } else { wanted };

                    hide_value(value, is_header, |text| hidden.name(&wanted, around, text));
                }
            }

            Value::Block(part) => hide_in(part, around, target, hidden),

            Value::List(items) => {
                for item in items {
                    if let Value::Block(inner) = item {
                        hide_in(inner, &constant(&inner.name), target, hidden);
                    }
                }
            }

            _ => {}
        }
    }
}

fn hide_value(value: &mut Value, is_header: bool, mut name: impl FnMut(&str) -> String) {
    let parts = match value {
        Value::Text(text) => vec![Part::Text(take(text))],
        Value::Secret(parts) => take(parts),
        _ => return,
    };

    let mut hidden = Vec::with_capacity(parts.len() + 1);

    for part in parts {
        let Part::Text(text) = part else {
            hidden.push(part);
            continue;
        };

        let is_first = is_header && hidden.is_empty();
        let scheme = SCHEMES.iter().find(|scheme| is_first && text.starts_with(**scheme));
        let scheme = scheme.copied().unwrap_or_default();
        let rest = &text[scheme.len()..];

        // Between two secrets, a colon or a space says nothing. A whole value is always hidden.
        let is_between = !hidden.is_empty() && !rest.contains(char::is_alphanumeric);

        if is_between {
            hidden.push(Part::Text(text));
            continue;
        }

        if !scheme.is_empty() {
            hidden.push(Part::Text(scheme.to_owned()));
        }

        if !rest.is_empty() || scheme.is_empty() {
            hidden.push(Part::Secret(name(rest)));
        }
    }

    *value = Value::Secret(hidden);
}

/// A name as the variables of an environment have it.
fn constant(name: &str) -> String {
    // It is shown to everybody.
    if reason(name, &Hidden::default()).is_some() {
        return "SECRET".to_owned();
    }

    let plain: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
        .collect();

    if plain.starts_with(|first: char| first.is_ascii_uppercase()) {
        plain
    } else {
        format!("SECRET_{plain}")
    }
}

/// Takes what looks like a secret out of the lines about what is missing, since they are always shown.
pub fn cover(left: &mut [Left], hidden: &Hidden) {
    for Left { what, why } in left {
        if reason(what, hidden).is_some() {
            "something with a name that looks like a secret".clone_into(what);
        }

        if reason(why, hidden).is_some() {
            "the reason has a text that looks like a secret".clone_into(why);
        }
    }
}

/// Whether a text looks like it has a secret in it.
pub fn is_suspect(text: &str) -> bool {
    reason(text, &Hidden::default()).is_some()
}

/// Whether a line has the first or the last mark of a private key.
pub fn has_private_key(text: &str) -> bool {
    text.contains("PRIVATE KEY-----") || text.contains("PRIVATE KEY BLOCK-----")
}

/// Whether the word after this one is most likely a secret, as in `--token abc`.
pub fn names_secret(word: &str) -> bool {
    word == "--key" || is_telling(word)
}

/// What a line has for a name such as `password`, or nothing when it only has the name. Unlike
/// [`is_suspect`], this takes every value for a secret, also a short word. It is for places where covering
/// too much harms nobody.
pub fn asked_value(line: &str) -> Option<&str> {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let is_around = |c: char| c.is_whitespace() || "\"'`\\*,[](){}".contains(c);
    let mut rest = line;
    let mut found = None;

    while let Some(start) = rest.find(is_part) {
        rest = &rest[start..];

        let (name, after) = rest.split_at(rest.find(|c| !is_part(c)).unwrap_or(rest.len()));

        rest = after;

        if !names_secret(name) {
            continue;
        }

        let value = match after.trim_start_matches(is_around).strip_prefix(['=', ':']) {
            Some(value) => value.trim_start_matches(['=', '>']),
            None if name.starts_with('-') => after,
            None => continue,
        };

        match value.trim_matches(is_around) {
            "" => found = Some(""),
            value => return Some(value),
        }
    }

    found
}

/// Looks for secrets in everything else, so that a person can look at them before anybody gets them.
pub fn suspects(blocks: &[Block], hidden: &Hidden) -> Vec<Suspect> {
    let mut search = Search { hidden, found: Vec::new() };

    for block in blocks {
        search.block(block, "");
    }

    let mut seen = HashSet::new();

    // One block can be in many others.
    search.found.retain(|suspect| seen.insert((suspect.place.clone(), suspect.why)));
    search.found
}

struct Search<'h> {
    hidden: &'h Hidden,
    found: Vec<Suspect>,
}

impl Search<'_> {
    /// `around` says where a block is that has no name.
    fn block(&mut self, block: &Block, around: &str) {
        let kind = &block.kind;

        let place = if block.name.is_empty() {
            format!("`{kind}` of {around}")
        } else if let Some(why) = reason(&block.name, self.hidden) {
            self.found.push(Suspect { place: format!("the name of one {kind}"), why });

            format!("one {kind}")
        } else {
            format!("the {kind} `{}`", block.name)
        };

        for field in &block.fields {
            self.value(&field.value, &format!("`{}` of {place}", field.name));
        }
    }

    fn text(&mut self, text: &str, place: &str) -> bool {
        let why = reason(text, self.hidden);

        if let Some(why) = why {
            self.found.push(Suspect { place: place.to_owned(), why });
        }

        why.is_some()
    }

    fn value(&mut self, value: &Value, place: &str) {
        match value {
            Value::Text(text) => {
                self.text(text, place);
            }

            Value::Secret(parts) => {
                for part in parts {
                    if let Part::Text(text) = part {
                        self.text(text, place);
                    }
                }
            }

            Value::List(items) => {
                // A key is often the word after its name, as in `--token abc`.
                let words: Vec<_> = items.iter().filter_map(Value::as_text).collect();

                let is_named = words.windows(2).any(|pair| {
                    pair[0].starts_with('-') && names_secret(pair[0]) && is_value(pair[1], true)
                });

                if is_named {
                    self.found.push(Suspect { place: place.to_owned(), why: NAMED });
                } else if words.is_empty() || !self.text(&words.join(" "), place) {
                    items.iter().for_each(|item| self.value(item, place));
                }
            }

            Value::Map(entries) => {
                for (key, value) in entries {
                    let is_found = match value.as_text() {
                        Some(text) if !text.contains(char::is_whitespace) => {
                            self.text(&format!("{key}=\"{text}\""), place)
                        }

                        _ => false,
                    };

                    if !is_found {
                        self.text(key, place);
                        self.value(value, place);
                    }
                }
            }

            Value::Block(block) => self.block(block, place),

            _ => {}
        }
    }
}

const NAMED: &str = "a value follows a word such as `token`";

fn reason(text: &str, hidden: &Hidden) -> Option<&'static str> {
    if hidden.private.iter().any(|value| text.contains(value.as_str())) {
        return Some("it has a value that is a secret somewhere else");
    }

    if has_private_key(text) {
        return Some("it has a private key");
    }

    let is_open = |address: &&str| {
        let mut found = text.split(*address).skip(1);

        found.any(|rest| rest.chars().take_while(|c| !ends_a_word(*c)).count() >= SHORTEST)
    };

    if OPEN_ADDRESSES.iter().any(is_open) {
        return Some("an address in it lets everybody in who knows it");
    }

    for word in text.split(ends_a_word) {
        if has_password(word) {
            return Some("an address in it has a password");
        }

        let parts =
            || word.split(['=', ':', '/', '?', '&', '@']).map(|part| part.trim_matches('.'));

        if parts().any(begins_like_a_key) {
            return Some("a word in it begins like a key");
        }

        if parts().any(is_random) {
            return Some("a word in it looks random");
        }
    }

    has_named_value(text).then_some(NAMED)
}

fn ends_a_word(c: char) -> bool {
    c.is_whitespace() || "\"'`,;()<>[]{}|\\".contains(c)
}

/// Whether a value that is in an environment is worth finding in other texts. Most are only settings.
fn is_private(name: &str, value: &str) -> bool {
    if is_telling(name) {
        return !is_example(value);
    }

    if value.contains("://") {
        return is_suspect(value);
    }

    value.contains(' ') || is_random(value) || begins_like_a_key(value)
}

/// Whether a name has a value after it, in any of the ways that settings, commands, addresses, and
/// headers have: `NAME=value`, `"name": "value"`, `--name value`, and `Bearer value`.
fn has_named_value(text: &str) -> bool {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut rest = text;
    let mut before = None;

    while let Some(start) = rest.find(is_part) {
        before = rest[..start].chars().next_back().or(before);
        rest = &rest[start..];

        let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);

        if names_a_value(name, before, after) {
            return true;
        }

        before = name.chars().next_back();
        rest = after;
    }

    false
}

fn names_a_value(name: &str, before: Option<char>, after: &str) -> bool {
    let is_flag = name.starts_with("--");

    // A sentence has `basic`, and a header has `Basic`.
    let is_scheme = SCHEMES.iter().any(|scheme| scheme.trim_end() == name) || name == "bearer";

    if is_scheme && after.starts_with(' ') {
        let value = value_in(after);

        // In a sentence, words follow these, and not digits.
        if has_digit(value) && is_value(value, false) {
            return true;
        }
    }

    // The way of `curl`, which has both in one word.
    if matches!(name, "-u" | "--user") {
        return value_in(after).split_once(':').is_some_and(|(person, password)| {
            person != password && has_digit(password) && is_value(password, true)
        });
    }

    // `key` alone is a word like any other, but not in these places.
    let is_asked = matches!(before, Some('?' | '&'));
    let is_key = (is_flag && name == "--key") || (is_asked && name.eq_ignore_ascii_case("key"));

    if !is_key && !is_telling(name) {
        return false;
    }

    let unquoted = after.trim_start_matches(['"', '\'', '\\']);
    let spaced = unquoted.trim_start_matches([' ', '\t']);

    let (value, is_set) = match spaced.strip_prefix(['=', ':']) {
        // `key := value` and `key => value` are two more ways.
        Some(rest) => (rest.trim_start_matches(['=', '>']), spaced.starts_with('=')),
        // In a sentence, any word can follow the name of a flag.
        None if is_flag && spaced.len() < unquoted.len() => (spaced, false),
        None => return false,
    };

    let is_quoted = value.trim_start().starts_with(['"', '\'', '\\']);
    let is_close = is_set && !value.starts_with(' ');
    let mut value = value_in(value);

    // `Authorization: Bearer abc` has one more word before the value.
    if SCHEMES.iter().any(|scheme| value.eq_ignore_ascii_case(scheme.trim_end()))
        && let Some((_, behind)) = after.split_once(value)
    {
        value = value_in(behind);
    }

    is_value(value, is_quoted || is_close) && (!is_key || has_digit(value))
}

fn has_digit(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
}

/// The first word of a text, without what is around it.
fn value_in(text: &str) -> &str {
    let is_around = |c: char| matches!(c, ' ' | '\t' | '"' | '\'' | '\\' | '*');

    let text = text.trim_start_matches(is_around);

    // It can also be on the next line.
    let text = text.strip_prefix('\n').unwrap_or(text).trim_start_matches(is_around);

    let mut letters = text.char_indices().enumerate();

    let end = letters
        .find(|(count, (_, c))| *count >= LONGEST || ends_a_word(*c) || *c == '&')
        .map_or(text.len(), |(_, (end, _))| end);

    // A call gives a value and is none.
    if text[end..].starts_with(['(', '[']) {
        ""
    } else {
        text[..end].trim_end_matches(['.', '!', '?', ':'])
    }
}

fn is_telling(name: &str) -> bool {
    let plain: String =
        name.chars().filter(|c| !matches!(c, '_' | '-')).map(|c| c.to_ascii_lowercase()).collect();

    let lower = name.to_ascii_lowercase();

    let is_variable = lower
        .strip_suffix("_key")
        .is_some_and(|which| !OPEN_KEYS.iter().any(|open| which.ends_with(open)));

    let is_short = SHORT_TELLING.iter().any(|short| {
        lower.strip_suffix(short).is_some_and(|rest| rest.is_empty() || rest.ends_with(['_', '-']))
    });

    is_variable || is_short || TELLING.iter().any(|telling| plain.ends_with(telling))
}

/// Whether this could be the secret itself, and not where to find it. `is_exact` says that no
/// sentence would have it there, so that also a word can be one.
fn is_value(value: &str, is_exact: bool) -> bool {
    let is_letters = value.chars().all(|c| c.is_ascii_alphabetic());

    let is_joined =
        value.chars().all(|c| c.is_ascii_lowercase() || "-_".contains(c)) && !is_letters;

    let is_lookup = value.starts_with(['$', '%', '-', '*', '/', '~', '.'])
        || LOOKUPS.iter().any(|lookup| value.starts_with(lookup))
        || value.split_once('.').is_some_and(|(object, field)| {
            let is_word =
                |word: &str| word.chars().all(|c| c.is_ascii_alphabetic() || "._".contains(c));

            is_word(object) && is_word(field)
        });

    value.len() >= SHORTEST_NAMED
        && !is_lookup
        && !is_joined
        && !value.starts_with("id=")
        && !is_example(value)
        && (!is_letters || is_exact || value.len() >= LONG / 2)
}

fn is_example(value: &str) -> bool {
    let value = value.to_ascii_lowercase();

    // `password` and `my-token` stand for one.
    let is_name = is_telling(&value) && !value.contains(|c: char| c.is_ascii_digit());

    is_name
        || DESCRIPTIONS.contains(&value.as_str())
        || EXAMPLES.iter().any(|example| value.contains(example))
}

fn begins_like_a_key(word: &str) -> bool {
    let has_digit = word.contains(|c: char| c.is_ascii_digit());

    word.len() >= SHORTEST
        && has_digit
        && BEGINNINGS.iter().any(|begin| {
            // Settings and functions begin with these, too, but go on with another `_`.
            word.strip_prefix(begin).is_some_and(|rest| {
                !matches!(*begin, "npm_" | "hf_") || rest.chars().all(|c| c.is_ascii_alphanumeric())
            })
        })
}

fn is_random(word: &str) -> bool {
    let has = |fits: fn(&char) -> bool| word.chars().any(|c| fits(&c));

    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_+".contains(c);

    word.len() >= LONG
        && word.chars().all(is_plain)
        && has(char::is_ascii_uppercase)
        && has(char::is_ascii_lowercase)
        && word.chars().filter(char::is_ascii_digit).count() >= 3
}

/// Whether an address has a password in it, as in `https://name:word@host`.
fn has_password(word: &str) -> bool {
    let Some((_, rest)) = word.split_once("://") else {
        return false;
    };

    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();

    let person = host.rsplit_once('@').and_then(|(person, _)| person.split_once(':'));

    // Databases on a machine of one's own often have the same word twice.
    person.is_some_and(|(name, password)| {
        !password.is_empty()
            && password != name
            && !password.starts_with('$')
            && !is_example(password)
    })
}
