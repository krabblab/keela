//! The settings with one value.
//!
//! See <https://docs.earendil.com/pi/latest/settings>.

use keela_target::values::{entries, field, get, list, option, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value, options};

use crate::describe::NAME;
use crate::options::{SETTINGS, TOOLS};

pub const NOTHING: &str = "a setup has nothing for this setting";
/// What Pi writes there by itself.
pub const KEPT: &str = "Pi keeps it there for itself";

const PROVIDER: &str = "defaultProvider";
const MODEL: &str = "defaultModel";

/// Those that Pi has itself. Others can come from an extension. See <https://docs.earendil.com/pi/latest/settings#tools>.
const KNOWN_TOOLS: [&str; 10] = [
    "read",
    "bash",
    "powershell",
    "edit",
    "write",
    "grep",
    "find",
    "ls",
    "codemode",
    "tool_search",
];

const RUNS: &str = "it names a program that Pi runs, and a setup only has those of servers";
const LOADS: &str = "it names programs that Pi loads, and a setup has nothing for them";

/// Those that Pi begins with when nobody says anything else.
const FIRST_TOOLS: [&str; 4] = ["read", "bash", "edit", "write"];

/// Settings that no setup has for a reason that is not obvious.
const REASONS: [(&str, &str); 16] = [
    ("packages", LOADS),
    ("extensions", LOADS),
    ("shellPath", RUNS),
    ("shellCommandPrefix", RUNS),
    ("npmCommand", RUNS),
    ("selfUpdateCommand", RUNS),
    ("externalEditor", RUNS),
    ("skills", "it names other places with skills. Give the skills to the setup"),
    ("prompts", "it names other places with commands, and a setup has nothing for them"),
    ("themes", "it names other places with themes, and a setup has nothing for them"),
    ("httpProxy", "it says where everything goes through, and can have a password"),
    ("lastChangelogVersion", KEPT),
    ("extensionChangelogVersions", KEPT),
    ("radiusIntroShown", KEPT),
    ("trackingId", KEPT),
    ("deviceId", KEPT),
];

/// All settings of a setup, each with the names that lead to it.
pub fn write(setup: &Block) -> Result<Vec<(Vec<String>, Value)>, Refused> {
    let mut found = Vec::new();

    if let Some(model) = setup.field("model").and_then(|field| field.value.as_text()) {
        let (provider, name) = parts_of(model).ok_or_else(|| {
            Refused::field("model", format!(
                "Pi needs the provider of a model before its name, and the setup `{}` has {model:?}. Write it as in \
                 \"anthropic/claude-sonnet-5-5\"",
                setup.name
            ))
        })?;

        found.push((vec![PROVIDER.to_owned()], text(provider)));
        found.push((vec![MODEL.to_owned()], text(name)));
    }

    let tools = option(setup, NAME, TOOLS.name).and_then(texts).unwrap_or_default();

    check_tools(&tools).map_err(|why| {
        Refused::field(TOOLS.field(), format!("the setup `{}`: {why}", setup.name))
    })?;

    found.extend(options::write(&SETTINGS, setup)?);

    // With an empty list at home and a project that takes one tool away, Pi would begin with the others again.
    let is_none = option(setup, NAME, TOOLS.name).is_some() && tools.is_empty();

    for (_, value) in found.iter_mut().filter(|(key, _)| is_none && key[..] == [TOOLS.key]) {
        *value = list(FIRST_TOOLS.iter().map(|tool| format!("-{tool}")));
    }

    Ok(found)
}

/// The provider of a model, and its name there, which can have a `/` in it, too.
fn parts_of(model: &str) -> Option<(&str, &str)> {
    model.split_once('/').filter(|(provider, name)| !provider.is_empty() && !name.is_empty())
}

fn check_tools(tools: &[String]) -> Result<(), String> {
    let name = TOOLS.name;

    for tool in tools {
        match tool.strip_prefix('-') {
            Some(known) if KNOWN_TOOLS.contains(&known) => {}

            Some(_) => {
                return Err(format!(
                    "`{name}` has {tool:?}, and Pi begins with no such tool, so nothing would go away. Write one such as \
                     `-bash`"
                ));
            }

            None => {}
        }
    }

    Ok(())
}

/// The model of a setup, and the options that a file gives. What no field can say goes to `left`, by its key.
pub fn read(
    scope: Scope,
    settings: &Value,
    left: &mut Vec<(String, String)>,
) -> (Option<Field>, Vec<Field>) {
    let word = |key: &str| get(settings, key).and_then(Value::as_text);

    let model = match (word(PROVIDER), word(MODEL)) {
        (Some(provider), Some(name)) if !provider.contains('/') => {
            let model = format!("{provider}/{name}");

            parts_of(&model).map(|_| field("model", text(&*model)))
        }

        _ => None,
    };

    if model.is_none() {
        for key in [PROVIDER, MODEL].into_iter().filter(|key| get(settings, key).is_some()) {
            left.push((
                key.to_owned(),
                "a setup only has a model together with its provider".to_owned(),
            ));
        }
    }

    let mut own = options::read(scope, &SETTINGS, settings, left);

    own.retain(|one| {
        let tools = texts(&one.value).filter(|_| one.name == TOOLS.name).unwrap_or_default();

        // Keela writes no tools in another way, because this list does not hold.
        if one.name == TOOLS.name && tools.is_empty() {
            left.push((
                TOOLS.key.to_owned(),
                "it is empty, and Pi begins with its usual tools again when a project takes one away. Give the \
                 setup `tools = []` once this line is gone"
                    .to_owned(),
            ));

            return false;
        }

        match check_tools(&tools) {
            Ok(()) => true,

            Err(why) => {
                left.push((TOOLS.key.to_owned(), why));
                false
            }
        }
    });

    unknown("", settings, left);

    (model, own)
}

/// Names the settings that nothing here reads.
fn unknown(before: &str, settings: &Value, left: &mut Vec<(String, String)>) {
    for (name, value) in entries(settings) {
        let key = format!("{before}{name}");

        // The address of its schema is for editors.
        let is_known = ["$schema", PROVIDER, MODEL].contains(&key.as_str())
            || SETTINGS.iter().any(|own| own.key == key);

        if is_known {
            continue;
        }

        let inner = format!("{key}.");
        let has_known = SETTINGS.iter().any(|own| own.key.starts_with(&inner));

        if has_known && matches!(value, Value::Map(_)) {
            unknown(&inner, value, left);
        } else {
            let why =
                REASONS.iter().find(|(name, _)| *name == key).map_or(NOTHING, |(_, why)| *why);

            left.push((key, why.to_owned()));
        }
    }
}
