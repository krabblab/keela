//! Subagents, each in a file of its own.
//!
//! See <https://learn.chatgpt.com/docs/agent-configuration/subagents#custom-agents>.

use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Refused, Scope, Value, toml};

use crate::describe::{NAME, TITLE};
use crate::options::{self, AGENT};
use crate::settings;

pub const NOTHING: &str = "a setup has nothing for this field of an agent";

/// What an agent has from the conversation that starts it, whatever its file says.
const INHERITED: [&str; 5] =
    ["sandbox_mode", "approval_policy", "model_provider", "mcp_servers", "service_tier"];

/// The file of an agent. The files of what it needs are for others to write.
pub fn write(agent: &Block) -> Result<String, Refused> {
    let Block { name, .. } = agent;

    let word = |field: &str| {
        let text = agent.field(field).and_then(|field| field.value.as_text());

        text.filter(|text| !text.trim().is_empty())
    };

    let needed = |field: &str| {
        word(field).ok_or_else(|| {
            Refused::field(
                field,
                format!(
                    "the agent `{name}` needs `{field}`, because Codex refuses an agent without it"
                ),
            )
        })
    };

    let mut fields = vec![("name", name.as_str()), ("description", needed("description")?)];

    fields.extend(word("model").map(|model| ("model", model)));

    let own = options::write(&AGENT, agent)?;

    for (key, value) in &own {
        fields.extend(key.first().map(String::as_str).zip(value.as_text()));
    }

    fields.push(("developer_instructions", needed("instructions")?));

    Ok(toml::write(&fields))
}

pub fn read(scope: Scope, file: &str, left: &mut Vec<(String, String)>) -> Result<Block, String> {
    let found = toml::read(file, TITLE)?;

    let needed = |key: &str| match get(&found, key).map(Value::as_text) {
        Some(Some(text)) if !text.trim().is_empty() => Ok(text),
        Some(_) => Err(format!("its `{key}` is no text that says something")),
        None => Err(format!("it has no `{key}`, so Codex refuses it")),
    };

    let name = needed("name")?;

    let mut fields = vec![
        field("description", text(needed("description")?)),
        field("instructions", text(needed("developer_instructions")?)),
    ];

    match get(&found, "model") {
        Some(model @ Value::Text(_)) => fields.push(field("model", model.clone())),
        Some(_) => return Err("its `model` is no text".to_owned()),

        None => {}
    }

    fields.extend(part(NAME, options::read(scope, &AGENT, &found, left)));

    for (key, _) in entries(&found) {
        let why = match key.as_str() {
            "name" | "description" | "developer_instructions" | "model" => continue,
            key if AGENT.iter().any(|own| own.key == key) => continue,

            // Both take something away, and without them the agent could do more than before.
            "features" | "skills" => {
                return Err(format!(
                    "it has `{key}`, which a setup has nothing for, and it can hold the agent back"
                ));
            }

            key if INHERITED.contains(&key) => {
                "it changes nothing, because an agent has what the conversation has that starts it"
            }

            "hooks" => "they run commands, and a setup has hooks only for all of it",
            key => settings::risk(key).unwrap_or(NOTHING),
        };

        left.push((key.clone(), why.to_owned()));
    }

    Ok(block("agent", name.trim(), fields))
}
