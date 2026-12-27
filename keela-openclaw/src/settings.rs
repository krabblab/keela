//! The settings with one value.
//!
//! See <https://docs.openclaw.ai/gateway/configuration-reference>.

use keela_target::values::{entries, field, get, option, text, texts};
use keela_target::{Block, Field, Scope, Value, options};

use crate::channels;
use crate::describe::NAME;
use crate::options::{DENIED_TOOLS, DM_SCOPE, MORE_TOOLS, Own, SETTINGS, TOOLS_PROFILE};
use crate::servers;
use crate::variables;

pub const NOTHING: &str = "a setup has nothing for this setting";
/// What OpenClaw writes there by itself.
pub const KEPT: &str = "OpenClaw keeps it there for itself";

const MODEL: [&str; 3] = ["agents", "defaults", "model"];

/// Which plugin remembers things: <https://docs.openclaw.ai/gateway/config-extensions>.
const MEMORY: [&str; 3] = ["plugins", "slots", "memory"];
const MEMORY_ON: &str = "memory-core";
const MEMORY_OFF: &str = "none";

/// What each person who writes to it gets, when there are several.
const APART: &str = "per-channel-peer";

const SECRET: &str = "it can have a password or a key. Keep it where it is";
const LOADS: &str = "it names programs that OpenClaw loads, and a setup has nothing for them";
const PEOPLE: &str = "it says who can do more than others, and a setup has nothing for it";

/// Settings that no setup has for a reason that is not obvious.
const REASONS: [(&str, &str); 15] = [
    (
        "tools.allow",
        "it takes away everything else, and a setup has `tools_profile`, `more_tools`, and `denied_tools` for that",
    ),
    ("$include", "it takes in another file, which an export does not read"),
    ("meta", KEPT),
    ("wizard", KEPT),
    ("env", SECRET),
    ("secrets", SECRET),
    ("auth", SECRET),
    ("models", SECRET),
    ("gateway", "it says how somebody reaches the Gateway, and can have a password"),
    ("hooks", LOADS),
    ("plugins", LOADS),
    ("commands", PEOPLE),
    ("accessGroups", PEOPLE),
    ("bindings", "it says which agent answers whom, and a setup has one agent there"),
    ("agents.entries", "each is an assistant with a home of its own, and a setup has one there"),
];

/// All settings of a setup, each with the names that lead to it. `people` is how many can write to it alone.
pub fn write(setup: &Block, people: usize) -> Result<Vec<(Vec<String>, Value)>, String> {
    if setup.listed("schedules").next().is_some() && !can_read(setup) {
        return Err(format!(
            "the setup `{}` has a schedule and no tool to open its file. Add \"read\" to `{}`, and take it out of `{}`",
            setup.name, MORE_TOOLS.name, DENIED_TOOLS.name
        ));
    }

    let mut found = Vec::new();
    let key = |names: [&str; 3]| names.map(str::to_owned).to_vec();

    if let Some(model) = setup.field("model").and_then(|field| field.value.as_text()) {
        if !is_model(model) {
            return Err(format!(
                "OpenClaw needs the provider of a model before its name, and the setup `{}` has {model:?}. Write it as in \
                 \"anthropic/claude-sonnet-5-5\"",
                setup.name
            ));
        }

        found.push((key(MODEL), text(model)));
    }

    if let Some(Value::Bool(is_on)) = setup.field("memory").map(|field| &field.value) {
        found.push((key(MEMORY), text(if *is_on { MEMORY_ON } else { MEMORY_OFF })));
    }

    found.extend(options::write(Scope::Home, &SETTINGS, setup)?);

    let scope: Vec<_> = DM_SCOPE.key.split('.').map(str::to_owned).collect();

    // By itself, all of them share one conversation, where each can ask what another one said.
    if people > 1 && !found.iter().any(|(key, _)| *key == scope) {
        found.push((scope, text(APART)));
    }

    Ok(found)
}

/// Whether the agent can open the file of a schedule. OpenClaw begins the job also when it cannot.
fn can_read(setup: &Block) -> bool {
    let word = option(setup, NAME, TOOLS_PROFILE.name).and_then(Value::as_text);

    let has = |own: &Own| {
        let tools = option(setup, NAME, own.name).and_then(texts).unwrap_or_default();

        tools.iter().any(|tool| ["read", "group:fs", "*"].contains(&tool.as_str()))
    };

    !has(&DENIED_TOOLS) && (!matches!(word, Some("minimal" | "messaging")) || has(&MORE_TOOLS))
}

fn is_model(model: &str) -> bool {
    model.split_once('/').is_some_and(|(provider, name)| !provider.is_empty() && !name.is_empty())
}

/// The fields of a setup and the options that a file gives. What no field can say goes to `left`, by its key.
pub fn read(settings: &Value, left: &mut Vec<(String, String)>) -> (Vec<Field>, Vec<Field>) {
    let at = |names: [&str; 3]| names.iter().try_fold(settings, |value, name| get(value, name));

    let mut fields = Vec::new();

    if let Some(model) = at(MODEL) {
        let name = model.as_text().or_else(|| get(model, "primary").and_then(Value::as_text));

        match name.filter(|name| is_model(name) && variables::read_plain(&text(*name)).is_ok()) {
            Some(name) => fields.push(field("model", text(name))),
            None => left.push((MODEL.join("."), "it names no provider and model".to_owned())),
        }

        for (key, _) in entries(model).iter().filter(|(key, _)| key != "primary") {
            left.push((format!("{}.{key}", MODEL.join(".")), NOTHING.to_owned()));
        }
    }

    match at(MEMORY).map(Value::as_text) {
        Some(Some(MEMORY_ON)) => fields.push(field("memory", Value::Bool(true))),
        Some(Some(MEMORY_OFF)) => fields.push(field("memory", Value::Bool(false))),
        Some(_) => left.push((MEMORY.join("."), LOADS.to_owned())),

        None => {}
    }

    let mut own = Vec::new();

    for one in options::read(Scope::Home, &SETTINGS, settings, left) {
        match variables::read_plain(&one.value) {
            Ok(value) => own.push(field(&one.name, value)),

            Err(why) => {
                let key =
                    SETTINGS.iter().find(|own| own.name == one.name).map_or("", |own| own.key);

                left.push((key.to_owned(), why));
            }
        }
    }

    unknown("", settings, left);

    (fields, own)
}

/// Names the settings that nothing here reads.
fn unknown(before: &str, settings: &Value, left: &mut Vec<(String, String)>) {
    let is_known = |key: &str| {
        ["$schema", channels::KEY].contains(&key)
            || key == servers::KEY.join(".")
            || key == MODEL.join(".")
            || key == MEMORY.join(".")
            || SETTINGS.iter().any(|own| own.key == key)
    };

    let leads = |inner: &str| {
        SETTINGS.iter().any(|own| own.key.starts_with(inner))
            || [servers::KEY.join("."), MODEL.join("."), MEMORY.join(".")]
                .iter()
                .any(|key| key.starts_with(inner))
    };

    for (name, value) in entries(settings) {
        let key = format!("{before}{name}");

        if is_known(&key) {
            continue;
        }

        let inner = format!("{key}.");

        if leads(&inner) && matches!(value, Value::Map(_)) {
            unknown(&inner, value, left);
            continue;
        }

        let why = REASONS
            .iter()
            .find(|(name, _)| key == *name || key.starts_with(&format!("{name}.")))
            .map_or(NOTHING, |(_, why)| *why);

        left.push((key, why.to_owned()));
    }
}
