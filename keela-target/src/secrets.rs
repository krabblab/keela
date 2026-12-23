//! Keeps the secrets of a person out of what they share.

use std::collections::{BTreeMap, BTreeSet};

use crate::setup::{Block, Part, Value};

/// Words that say how a header proves something, and are no secret themselves.
const SCHEMES: [&str; 3] = ["Bearer ", "Basic ", "Token "];

/// How keys of well-known services begin.
const BEGINNINGS: [&str; 17] = [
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
];

/// Names after which a value is rarely for everybody.
const TELLING: [&str; 8] =
    ["token", "secret", "password", "passwd", "api_key", "apikey", "api-key", "access_key"];

/// Shorter than any key, but longer than most words.
const SHORTEST: usize = 12;

/// From here on, a word of mixed letters and digits is most likely made by a machine.
const LONG: usize = 32;

/// What was hidden in an export.
#[derive(Default)]
pub struct Hidden {
    /// The value behind each name. It must never be shown.
    values: BTreeMap<String, String>,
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

        self.values.insert(name.clone(), value.to_owned());
        self.names.insert(name.clone());

        name
    }
}

/// Puts a name in the place of each value in an environment or in headers, whatever it is: nobody can
/// tell for sure that one is no secret.
pub fn hide(blocks: &mut [Block]) -> Hidden {
    let mut hidden = Hidden::default();

    // A name that is there already means something else than one that is made up.
    blocks.iter().for_each(|block| learn(block, &mut hidden.names));
    blocks.iter_mut().for_each(|block| hide_in(block, &mut hidden));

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

fn hide_in(block: &mut Block, hidden: &mut Hidden) {
    let around = constant(&block.name);

    for field in &mut block.fields {
        let is_header = field.name == "headers";

        match &mut field.value {
            Value::Map(entries) if is_header || field.name == "environment" => {
                for (key, value) in entries {
                    let Value::Text(text) = value else { continue };

                    // Many servers have a header with the same name.
                    let wanted = constant(key);
                    let wanted = if is_header { format!("{around}_{wanted}") } else { wanted };

                    let scheme =
                        SCHEMES.iter().find(|scheme| is_header && text.starts_with(**scheme));

                    let scheme = scheme.copied().unwrap_or_default();
                    let name = hidden.name(&wanted, &around, &text[scheme.len()..]);

                    let mut parts = vec![Part::Secret(name)];

                    if !scheme.is_empty() {
                        parts.insert(0, Part::Text(scheme.to_owned()));
                    }

                    *value = Value::Secret(parts);
                }
            }

            Value::List(items) => {
                for item in items {
                    if let Value::Block(inner) = item {
                        hide_in(inner, hidden);
                    }
                }
            }

            _ => {}
        }
    }
}

/// A name as the variables of an environment have it.
fn constant(name: &str) -> String {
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

/// Looks for secrets in everything else, so that a person can look at them before anybody gets them.
pub fn suspects(blocks: &[Block], hidden: &Hidden) -> Vec<Suspect> {
    let mut found = Vec::new();

    for block in blocks {
        suspect(block, &format!("the {} `{}`", block.kind, block.name), hidden, &mut found);
    }

    found.dedup();
    found
}

fn suspect(block: &Block, around: &str, hidden: &Hidden, found: &mut Vec<Suspect>) {
    fn look(value: &Value, place: &str, hidden: &Hidden, found: &mut Vec<Suspect>) {
        let mut text = |text: &str| {
            if let Some(why) = reason(text, hidden) {
                found.push(Suspect { place: place.to_owned(), why });
            }
        };

        match value {
            Value::Text(whole) => text(whole),

            Value::Secret(parts) => {
                for part in parts {
                    if let Part::Text(part) = part {
                        text(part);
                    }
                }
            }

            Value::List(items) => {
                // A key is often the word after its name, as in `--token abc`.
                let words: Vec<_> = items.iter().filter_map(Value::as_text).collect();

                let is_named = words.windows(2).any(|pair| {
                    pair[0].starts_with('-') && is_telling(pair[0]) && is_value(pair[1])
                });

                if is_named {
                    found.push(Suspect { place: place.to_owned(), why: NAMED });
                }

                items.iter().for_each(|item| look(item, place, hidden, found));
            }

            Value::Map(entries) => {
                for (key, value) in entries {
                    let named = value.as_text().filter(|value| is_telling(key) && is_value(value));

                    if named.is_some() {
                        found.push(Suspect { place: place.to_owned(), why: NAMED });
                    } else {
                        look(value, place, hidden, found);
                    }
                }
            }

            Value::Block(block) if block.name.is_empty() => {
                let inside = format!("`{}` in {}", block.kind, place);

                suspect(block, &inside, hidden, found);
            }

            Value::Block(block) => {
                suspect(block, &format!("the {} `{}`", block.kind, block.name), hidden, found);
            }

            _ => {}
        }
    }

    for field in &block.fields {
        look(&field.value, &format!("`{}` of {around}", field.name), hidden, found);
    }
}

const NAMED: &str = "a value follows a word such as `token`";

fn reason(text: &str, hidden: &Hidden) -> Option<&'static str> {
    // Short ones, such as `1` or `true`, are in many texts.
    if hidden.values.values().any(|value| value.len() >= 8 && text.contains(value.as_str())) {
        return Some("it has a value that is a secret somewhere else");
    }

    if text.contains("PRIVATE KEY-----") {
        return Some("it has a private key");
    }

    let breaks = |c: char| c.is_whitespace() || "\"'`,;()<>[]{}|".contains(c);

    for word in text.split(breaks) {
        if has_password(word) {
            return Some("an address in it has a password");
        }

        let parts =
            || word.split(['=', ':', '/', '?', '&', '@']).map(|part| part.trim_matches('.'));

        if parts().any(|part| {
            part.len() >= SHORTEST && BEGINNINGS.iter().any(|begin| part.starts_with(begin))
        }) {
            return Some("a word in it begins like a key");
        }

        if parts().any(is_random) {
            return Some("a word in it looks random");
        }
    }

    let mut words = text.split(breaks).filter(|word| !word.is_empty()).peekable();

    while let Some(word) = words.next() {
        let named = word.split_once(['=', ':']).is_some_and(|(name, value)| {
            let value =
                if value.is_empty() { words.peek().copied().unwrap_or_default() } else { value };

            is_telling(name) && is_value(value)
        });

        // An address has its values far behind the first colon.
        let asked = word.split(['?', '&']).skip(1).filter_map(|pair| pair.split_once('='));

        if named || asked.into_iter().any(|(name, value)| is_telling(name) && is_value(value)) {
            return Some(NAMED);
        }
    }

    None
}

fn is_telling(name: &str) -> bool {
    let name = name.to_ascii_lowercase();

    TELLING.iter().any(|telling| name.ends_with(telling))
}

/// Whether this could be the secret itself, and not where to find it.
fn is_value(value: &str) -> bool {
    value.len() >= 8
        && !value.starts_with(['$', '%', '-', '*'])
        && !value.chars().all(|c| c.is_ascii_alphabetic())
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

/// Whether an address has a password in it, as in `https://name:word@example.com`.
fn has_password(word: &str) -> bool {
    let Some((_, rest)) = word.split_once("://") else {
        return false;
    };

    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();

    host.rsplit_once('@')
        .and_then(|(person, _)| person.split_once(':'))
        .is_some_and(|(_, password)| !password.is_empty() && !password.starts_with('$'))
}
