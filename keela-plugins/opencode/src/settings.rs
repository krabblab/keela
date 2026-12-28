//! What stands in the configuration beside servers, instructions, and rules.
//!
//! See <https://opencode.ai/docs/config#schema>.

use keela_target::values::{entries, field, get, option, text};
use keela_target::{Block, Field, Refused, Scope, Value, options};

use crate::config::look_at;
use crate::describe::NAME;
use crate::options::SETTINGS;
use crate::{instructions, rules};

pub const NOTHING: &str = "a setup has nothing for this setting";

/// Where the servers stand.
pub const SERVERS: &str = "mcp";

/// Whether OpenCode looks for a newer version, and installs it.
const UPDATE: &str = "update";

/// All settings of a setup, each with the names that lead to it.
pub fn write(scope: Scope, setup: &Block) -> Result<Vec<(Vec<String>, Value)>, Refused> {
    let mut found = Vec::new();

    if let Some(model) = setup.field("model").and_then(|field| field.value.as_text()) {
        let whose = format!("the setup `{}`", setup.name);

        check_model(&whose, model)?;

        if model.contains('#') {
            return Err(Refused::field(
                "model",
                format!(
                    "the model {model:?} of {whose} has a variant after its `#`, and OpenCode only keeps that for an \
                     agent. Take it out"
                ),
            ));
        }

        found.push((vec!["model".to_owned()], text(model)));
    }

    found.extend(options::write(&SETTINGS, setup)?);

    // It would put another version in the place of the one that Keela installed.
    if scope == Scope::Home && option(setup, NAME, "version").is_some() {
        found.push((vec![UPDATE.to_owned()], text("disable")));
    }

    for (_, value) in &found {
        look_at(value).map_err(|why| format!("the setup `{}`: {why}", setup.name))?;
    }

    Ok(found)
}

/// OpenCode has models of many companies, and only finds one with the name of its provider.
pub fn check_model(whose: &str, model: &str) -> Result<(), Refused> {
    let is_known = model.split_once('/').is_some_and(|(provider, name)| {
        !provider.is_empty()
            && !provider.contains('#')
            && !name.is_empty()
            && !name.starts_with('#')
            && !name.ends_with('#')
            && name.matches('#').count() <= 1
    });

    if is_known {
        return Ok(());
    }

    Err(Refused::field(
        "model",
        format!(
            "OpenCode needs the provider of a model before its name, and {whose} has {model:?}. Write it as in \
             \"anthropic/claude-sonnet-5-5\""
        ),
    ))
}

/// The fields of a setup that the settings give, the shared ones and those only for OpenCode. What no field can say
/// goes to `left`, by its key.
pub fn read(
    scope: Scope,
    settings: &Value,
    left: &mut Vec<(String, String)>,
) -> (Vec<Field>, Vec<Field>) {
    let mut fields = Vec::new();

    if let Some(model) = get(settings, "model") {
        let known = model
            .as_text()
            .filter(|model| check_model("", model).is_ok())
            .filter(|_| look_at(model).is_ok());

        let mut leave = |why: &str| left.push(("model".to_owned(), why.to_owned()));

        match known {
            Some(model) if model.contains('#') => {
                leave("OpenCode only keeps the variant after a `#` for an agent. Take it out");
            }

            Some(model) => fields.push(field("model", text(model))),

            None => leave(
                "a setup only has a model with its provider, as in `anthropic/claude-sonnet-5-5`",
            ),
        }
    }

    let is_plain = |value: &Value| look_at(value).is_ok();

    let own = options::read(scope, &SETTINGS, settings, left);

    let (own, odd): (Vec<_>, Vec<_>) = own.into_iter().partition(|own| is_plain(&own.value));

    left.extend(
        odd.into_iter()
            .map(|own| (own.name, "it is somewhere else, in a variable or a file".to_owned())),
    );

    (fields, own)
}

/// Settings that say what can run, or who is asked before it does.
const LIMITS: [&str; 5] = ["policies", "permission", "tools", "experimental", "subagent_depth"];

/// Settings that run a program, or can name one.
const COMMANDS: [&str; 6] = ["plugins", "plugin", "formatter", "lsp", "shell", "identities"];

/// Settings that send work to another place, or have the keys for it.
const ELSEWHERE: [&str; 7] = [
    "providers",
    "provider",
    "enterprise",
    "server",
    "websearch",
    "disabled_providers",
    "enabled_providers",
];

/// What nothing here reads in a configuration, with the reason. One that matters for safety says so.
pub fn unknown(settings: &Value) -> Vec<(String, String)> {
    let is_read = |key: &str| {
        // It only names the schema for editors.
        matches!(key, "$schema" | "model" | SERVERS | instructions::KEY | rules::KEY)
            || SETTINGS.iter().any(|own| own.key == key)
    };

    let others = entries(settings).iter().map(|(key, _)| key.as_str()).filter(|key| !is_read(key));

    others.map(|key| (key.to_owned(), reason(key).to_owned())).collect()
}

fn reason(key: &str) -> &'static str {
    if LIMITS.contains(&key) {
        "it has a say in what can run or what people are asked, and a setup has nothing for it"
    } else if COMMANDS.contains(&key) {
        "it can run a program, and a setup only has those of servers"
    } else if ELSEWHERE.contains(&key) {
        "it says where the work goes, and can have a key"
    } else {
        match key {
            "agents" | "agent" | "mode" => {
                "a setup only takes an agent from a file of its own in `agents/`. Move it there first"
            }

            "skills" => "it names other places with skills. Give the skills to the setup",
            "references" | "reference" => "it names other folders and repositories to look into",
            "commands" | "command" => "a setup has nothing for a command. Make a skill of it first",
            UPDATE => "a setup can only turn it off, and does so when it has a `version`",
            _ => NOTHING,
        }
    }
}
