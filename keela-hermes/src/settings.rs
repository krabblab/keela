//! The settings with one value.
//!
//! See <https://hermes-agent.nousresearch.com/docs/user-guide/configuration>.

use keela_target::values::{entries, field, get, text};
use keela_target::{Block, Field, Scope, Value, options};

use crate::channels;
use crate::options::SETTINGS;
use crate::servers;
use crate::variables;

pub const NOTHING: &str = "a setup has nothing for this setting";
/// What Hermes writes there by itself.
pub const KEPT: &str = "Hermes keeps it there for itself";

const MODEL: &str = "model.default";
/// The other name that Hermes takes for it.
const MODEL_TOO: &str = "model.model";

/// Both of its memories, what it knows about its work and about the person. With one of them, it still remembers:
/// <https://hermes-agent.nousresearch.com/docs/user-guide/features/memory#configuration>.
const MEMORY: [&str; 2] = ["memory.memory_enabled", "memory.user_profile_enabled"];

const SECRET: &str = "it can have a password or a key. Keep it where it is";
const LOADS: &str = "it names programs that Hermes runs, and a setup has nothing for them";

/// Settings that no setup has for a reason that is not obvious.
const REASONS: [(&str, &str); 11] = [
    ("_config_version", KEPT),
    ("command_allowlist", KEPT),
    ("onboarding", KEPT),
    ("model.api_key", SECRET),
    ("providers", SECRET),
    ("custom_providers", SECRET),
    ("secrets", LOADS),
    ("hooks", LOADS),
    ("quick_commands", LOADS),
    ("plugins", LOADS),
    (
        "platforms",
        "it says who can write to Hermes, and a setup only has what stands in `.env` for that",
    ),
];

fn path(key: &str) -> Vec<String> {
    key.split('.').map(str::to_owned).collect()
}

fn at<'v>(settings: &'v Value, key: &str) -> Option<&'v Value> {
    key.split('.').try_fold(settings, get)
}

/// All settings of a setup, each with the names that lead to it.
pub fn write(setup: &Block) -> Result<Vec<(Vec<String>, Value)>, String> {
    let mut found = Vec::new();

    if let Some(model) = setup.field("model").and_then(|field| field.value.as_text()) {
        found.push((path(MODEL), text(model)));
    }

    if let Some(is_on) = setup.field("memory").map(|field| &field.value) {
        found.extend(MEMORY.map(|key| (path(key), is_on.clone())));
    }

    found.extend(options::write(Scope::Home, &SETTINGS, setup)?);

    Ok(found)
}

/// The fields of a setup and the options that a file gives. What no field can say goes to `left`, by its key.
pub fn read(settings: &Value, left: &mut Vec<(String, String)>) -> (Vec<Field>, Vec<Field>) {
    let mut fields = Vec::new();

    let model = get(settings, "model").filter(|model| model.as_text().is_some());
    let model = model.or_else(|| at(settings, MODEL)).or_else(|| at(settings, MODEL_TOO));

    match model.map(|model| (model.as_text(), variables::read_plain(model))) {
        Some((Some(name), Ok(_))) if !name.is_empty() => fields.push(field("model", text(name))),
        Some(_) => left.push((MODEL.to_owned(), "it names no model".to_owned())),

        None => {}
    }

    match MEMORY.map(|key| at(settings, key)) {
        [None, None] => {}

        // Each is on by itself.
        both => {
            let [work, person] = both.map(|one| one != Some(&Value::Bool(false)));

            if work == person {
                fields.push(field("memory", Value::Bool(work)));
            } else {
                left.push((
                    "memory".to_owned(),
                    "one of its two memories is on and the other one off, and a setup has both or none"
                        .to_owned(),
                ));
            }
        }
    }

    let settings = &with_words(settings);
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

/// Without quotes, `off` is `false` in this file, and Hermes takes it for the word.
fn with_words(settings: &Value) -> Value {
    let word = |(key, value): &(String, Value)| match value {
        Value::Bool(false) if key == "mode" => (key.clone(), text("off")),
        other => (key.clone(), other.clone()),
    };

    let whole = entries(settings).iter().map(|(key, value)| match value {
        Value::Map(inner) if key == "approvals" => {
            (key.clone(), Value::Map(inner.iter().map(word).collect()))
        }

        other => (key.clone(), other.clone()),
    });

    Value::Map(whole.collect())
}

/// Names the settings that nothing here reads.
fn unknown(before: &str, settings: &Value, left: &mut Vec<(String, String)>) {
    let known =
        || SETTINGS.iter().map(|own| own.key).chain(MEMORY).chain([MODEL, MODEL_TOO, servers::KEY]);

    for (name, value) in entries(settings) {
        let key = format!("{before}{name}");

        if known().any(|known| known == key) || channels::reads(&key) {
            continue;
        }

        let inner = format!("{key}.");
        let leads = known().any(|known| known.starts_with(&inner));

        if key == "model" && value.as_text().is_some() {
            continue;
        }

        if (leads || channels::is_platform(&key)) && matches!(value, Value::Map(_)) {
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
