//! The named agents of Krabb, which other agents can ask.
//!
//! See <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/configuration.md#named-agents-and-remote-clients>.

use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Scope, Value};

use crate::describe::NAME;
use crate::options::{self, AGENT, is_id, mistake};

const MOST_BYTES: usize = 4096;

/// The entry of an agent.
pub fn write(scope: Scope, agent: &Block) -> Result<Value, String> {
    let Block { name, .. } = agent;

    if !is_id(name) {
        let fixed = name.to_ascii_lowercase().replace('_', "-");

        return Err(format!(
            "Krabb takes no agent with the name `{name}`, only small letters, digits, and `-`. Name it as in \
             `const helper = agent {fixed:?} {{ ... }}`"
        ));
    }

    let own = options::write(scope, &AGENT, agent)?;

    if own.is_empty() {
        return Err(format!(
            "the agent `{name}` needs `provider`, because Krabb refuses an agent without it. Write \
             `krabb {{ provider = \"openai\" }}` with the plugin that its model comes from"
        ));
    }

    let mut found: Vec<_> =
        own.into_iter().map(|(key, value)| (key.join("."), value.clone())).collect();

    for name in ["model", "instructions"] {
        found.extend(agent.field(name).map(|field| (name.to_owned(), field.value.clone())));
    }

    match found.iter().find_map(|(name, value)| wrong(name, value)) {
        Some(wrong) => Err(format!("the agent `{name}` cannot be written: {wrong}")),
        None => Ok(Value::Map(found)),
    }
}

pub fn read(scope: Scope, name: &str, agent: &Value) -> Result<Block, String> {
    let mut left = Vec::new();
    let own = options::read(scope, &AGENT, agent, &mut left);

    let known = |key: &str| matches!(key, "provider" | "model" | "instructions");

    // Krabb refuses the whole file for one.
    if let Some((key, _)) = entries(agent).iter().find(|(key, _)| !known(key)) {
        return Err(format!("it has `{key}`, which Krabb has nothing for"));
    }

    let mut fields = Vec::new();

    for key in ["model", "instructions"] {
        match get(agent, key) {
            Some(Value::Text(value)) => fields.push(field(key, text(value))),
            Some(_) => return Err(format!("its `{key}` is no text")),

            None => {}
        }
    }

    fields.extend(part(NAME, own));

    let agent = block("agent", name, fields);

    write(scope, &agent)?;

    Ok(agent)
}

fn wrong(name: &str, value: &Value) -> Option<String> {
    let is_odd = |text: &str| text.contains(|letter: char| letter.is_control() && letter != '\n');

    match (name, value.as_text()) {
        ("instructions", Some(text)) if text.len() > MOST_BYTES => Some(format!(
            "`instructions` has {} bytes, and Krabb takes {MOST_BYTES}. Make it shorter",
            text.len()
        )),

        ("instructions", Some(text)) if is_odd(text) => Some(
            "`instructions` has a tab or another letter that nobody sees, and Krabb takes only the ends of lines"
                .to_owned(),
        ),

        _ => mistake(name, value),
    }
}
