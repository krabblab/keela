//! What a setup lets a target do, in words for people who have to agree to it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::describe::Description;
use crate::reduce::only_for;
use crate::secrets::is_suspect;
use crate::setup::{Block, Field, Part, Value};
use crate::verify::is_permission;

/// Something that can run, connect, or go beyond what a target does by itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ability {
    pub kind: AbilityKind,
    /// The same as long as it is about the same thing, such as `tickets` for a server.
    pub name: String,
    /// What it does. A secret has only its name here.
    pub does: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityKind {
    /// A command that the target runs by itself.
    Hook,
    /// Files that come with a skill, which an agent can run.
    Skill,
    /// An MCP server, which is a command or an address.
    Server,
    /// Who can write to an agent, and where.
    Channel,
    /// What an agent does without anybody asking.
    Schedule,
    /// What an agent may do, or never does.
    Permission,
    /// An option that only this target has, whose effect Keela does not know.
    Option,
}

impl AbilityKind {
    pub fn text(self) -> &'static str {
        match self {
            Self::Hook => "hook",
            Self::Skill => "skill",
            Self::Server => "server",
            Self::Channel => "channel",
            Self::Schedule => "schedule",
            Self::Permission => "permission",
            Self::Option => "option",
        }
    }
}

/// Everything that a setup lets a target do, each once and in order.
pub fn abilities(blocks: &[Block], target: &Description) -> Vec<Ability> {
    let mut found = BTreeSet::new();

    // What the target has nothing for goes nowhere, so nobody has to think about it.
    for block in only_for(blocks, target) {
        look(&block, target, &mut found);
    }

    let mut abilities: Vec<Ability> = Vec::new();

    // Two agents can have different things with one name, and nobody may see only the first.
    for ability in found {
        match abilities.last_mut() {
            Some(last) if (last.kind, &last.name) == (ability.kind, &ability.name) => {
                last.does = format!("{}, and elsewhere {}", last.does, ability.does);
            }

            _ => abilities.push(ability),
        }
    }

    abilities
}

fn look(block: &Block, target: &Description, found: &mut BTreeSet<Ability>) {
    let mut add = |kind, name: String, does| found.insert(Ability { kind, name, does });

    match block.kind.as_str() {
        "hook" => {
            add(AbilityKind::Hook, block.name.clone(), hook(block));
        }

        "mcp" => {
            add(AbilityKind::Server, block.name.clone(), server(block));
        }

        "channel" => {
            add(AbilityKind::Channel, block.name.clone(), channel(block));
        }

        "schedule" => {
            add(AbilityKind::Schedule, block.name.clone(), schedule(block));
        }

        "skill" => {
            if let Some(Value::Map(files)) = block.field("files").map(|field| &field.value) {
                let files: Vec<_> =
                    files.iter().map(|(path, _)| format!("`{}`", quoted(path))).collect();

                if !files.is_empty() {
                    let does = format!("brings {}", files.join(", "));

                    add(AbilityKind::Skill, block.name.clone(), does);
                }
            }
        }

        _ => {}
    }

    let owner = format!("{} {}", block.kind, block.name);

    for field in &block.fields {
        match &field.value {
            Value::Block(inner) => {
                let (kind, prefix) = if is_permission(&inner.kind) {
                    (AbilityKind::Permission, format!("{owner}, {}", inner.kind))
                } else if inner.kind == target.name {
                    (AbilityKind::Option, owner.clone())
                } else {
                    continue;
                };

                // Whoever installs a program answers a question of its own about it.
                let is_asked = |field: &&Field| {
                    kind == AbilityKind::Option && target.is_version(&block.kind, &field.name)
                };

                for field in inner.fields.iter().filter(|field| !is_asked(field)) {
                    add(kind, format!("{prefix} {}", field.name), shown(&field.value));
                }
            }

            Value::Bool(_) if (block.kind.as_str(), field.name.as_str()) == ("setup", "memory") => {
                add(AbilityKind::Permission, format!("{owner}, memory"), shown(&field.value));
            }

            Value::List(_) if field.name == "tools" && block.kind != "hook" => {
                add(AbilityKind::Permission, format!("{owner}, tools"), shown(&field.value));
            }

            _ => {}
        }
    }

    for field in &block.fields {
        for inner in block.listed(&field.name) {
            look(inner, target, found);
        }
    }
}

fn hook(block: &Block) -> String {
    let mut does = format!("runs `{}`", command(block));

    if let Some(on) = block.field("on") {
        does = format!("{does} on {}", shown(&on.value));
    }

    match block.field("tools") {
        Some(tools) => format!("{does}, for {}", shown(&tools.value)),
        None => does,
    }
}

fn channel(block: &Block) -> String {
    let given = |name: &str| block.field(name).map(|field| shown(&field.value));
    let platform = given("platform").unwrap_or_default();

    let mut who = Vec::new();

    if let Some(people) = given("people") {
        who.push(people);
    }

    if let Some(groups) = given("groups") {
        who.push(format!("everybody in the groups {groups}"));
    }

    let mut does = format!("answers on {platform}: {}", who.join(", and "));

    if let Some(Field { value: Value::Bool(false), .. }) = block.field("mention") {
        does.push_str(", also when nobody names it");
    }

    match given("token") {
        Some(token) => format!("{does}. It gets {token}"),
        None => does,
    }
}

fn schedule(block: &Block) -> String {
    let given = |name: &str| block.field(name).map(|field| shown(&field.value));

    let mut does = format!("begins by itself at {}", given("cron").unwrap_or_default());

    for (name, before) in [("timezone", " in"), ("channels", ", and answers in"), ("to", " to")] {
        if let Some(value) = given(name) {
            does = format!("{does}{before} {value}");
        }
    }

    match given("instructions") {
        Some(work) => format!("{does}: {work}"),
        None => does,
    }
}

fn server(block: &Block) -> String {
    let (does, more) = match block.field("url") {
        Some(url) => (format!("connects to `{}`", quoted(&text(&url.value))), "headers"),
        None => (format!("runs `{}`", command(block)), "environment"),
    };

    // A variable can make a harmless command run something else, and a header can send a secret away.
    match block.field(more).map(|field| &field.value) {
        Some(Value::Map(entries)) if !entries.is_empty() => {
            let entries = entries.iter().map(|(name, value)| {
                let value = text(value);

                if is_suspect(&value) {
                    format!("`{}` is hidden, because it looks like a secret", quoted(name))
                } else {
                    format!("`{}` is `{}`", quoted(name), quoted(&value))
                }
            });

            format!("{does}, where {}", entries.collect::<Vec<_>>().join(" and "))
        }

        _ => does,
    }
}

/// The words of a command, so that one with a space in it does not look like two.
fn command(block: &Block) -> String {
    let words: Vec<_> = match block.field("run").map(|field| &field.value) {
        Some(Value::List(words)) => words.iter().map(text).collect(),
        // One text is a whole command for a shell.
        Some(command) => return quoted(&text(command)),
        None => return String::new(),
    };

    let is_odd = |letter: char| letter.is_whitespace() || matches!(letter, '"' | '\\');
    let is_plain = |word: &str| !word.is_empty() && !word.contains(is_odd);
    let word = |word: &String| if is_plain(word) { word.clone() } else { format!("{word:?}") };

    quoted(&words.iter().map(word).collect::<Vec<_>>().join(" "))
}

/// One in the text would end it early, and the rest would look like the words of Keela.
fn quoted(text: &str) -> String {
    text.replace('`', "\u{fffd}")
}

fn shown(value: &Value) -> String {
    match value {
        Value::List(items) if items.is_empty() => "nothing".to_owned(),
        Value::List(items) => items.iter().map(shown).collect::<Vec<_>>().join(", "),

        Value::Map(entries) => {
            let entry =
                |(name, value): &(String, Value)| format!("`{}` is {}", quoted(name), shown(value));

            entries.iter().map(entry).collect::<Vec<_>>().join(", ")
        }

        Value::Block(block) => format!("`{}`", quoted(&block.name)),
        Value::Bool(_) | Value::Int(_) | Value::Decimal(_) => text(value),

        _ => format!("`{}`", quoted(&text(value))),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::Bool(yes) => yes.to_string(),
        Value::Int(number) => number.to_string(),

        Value::Text(text)
        | Value::Decimal(text)
        | Value::Duration(text)
        | Value::Tokens(text)
        | Value::Usd(text)
        | Value::Eur(text)
        | Value::Gbp(text) => text.clone(),

        Value::Secret(parts) => parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => text.clone(),
                Part::Secret(name) => format!("${{{name}}}"),
            })
            .collect(),

        Value::List(_) | Value::Map(_) | Value::Block(_) => shown(value),
    }
}
