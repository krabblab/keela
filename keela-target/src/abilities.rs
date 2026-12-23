//! What a setup lets a target do, in words for people who have to agree to it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::describe::Description;
use crate::reduce::only_for;
use crate::setup::{Block, Part, Value};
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
    /// An MCP server, which is a command or an address.
    Server,
    /// What an agent may do, or never does.
    Permission,
    /// An option that only this target has, whose effect Keela does not know.
    Option,
}

impl AbilityKind {
    pub fn text(self) -> &'static str {
        match self {
            Self::Hook => "hook",
            Self::Server => "server",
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

    found.into_iter().collect()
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

                for field in &inner.fields {
                    add(kind, format!("{prefix} {}", field.name), shown(&field.value));
                }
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

fn server(block: &Block) -> String {
    match block.field("url") {
        Some(url) => format!("connects to `{}`", quoted(&text(&url.value))),
        None => format!("runs `{}`", command(block)),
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

    let is_plain = |word: &str| !word.is_empty() && !word.contains([' ', '\t', '\n', '"', '\\']);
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
