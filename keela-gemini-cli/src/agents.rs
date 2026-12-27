//! Subagents, each in a file of its own.
//!
//! See <https://geminicli.com/docs/core/subagents#creating-custom-subagents>.

use keela_target::options;
use keela_target::values::{block, entries, field, get, list, option, part, text, texts};
use keela_target::{Block, Scope, Value, frontmatter};

use crate::describe::NAME;
use crate::options::{AGENT, OTHER_TOOLS};
use crate::tools;

pub const NOTHING: &str = "a setup has nothing for this field of an agent";

/// Its own servers. In a file for one agent, Gemini CLI takes no variable whose name looks like a secret, so Keela gives
/// servers to the settings.
const SERVERS: &str = "mcp_servers";

const ONLY_FOR_ONE: &str = "only this agent has them, and a setup gives its servers to everybody. Move them to the settings";

/// The file of an agent. Its skills and its servers are for others to write.
///
/// Gemini CLI refuses the whole file for one value that it does not take.
pub fn write(scope: Scope, agent: &Block) -> Result<String, String> {
    let Block { name, .. } = agent;
    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    if name.chars().any(|letter| letter.is_ascii_uppercase()) {
        return Err(format!(
            "Gemini CLI refuses the agent `{name}`, because its name has a large letter. Write it with small ones"
        ));
    }

    let description = word("description").filter(|text| !text.trim().is_empty()).ok_or_else(|| {
        format!(
            "the agent `{name}` needs a `description`, because Gemini CLI refuses an agent without one"
        )
    })?;

    let mut fields = vec![
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), text(description)),
    ];

    if let Some(tools) = only_tools(agent)? {
        fields.push(("tools".to_owned(), list(tools)));
    }

    fields.extend(word("model").map(|model| ("model".to_owned(), text(model))));

    for (key, value) in options::write(scope, &AGENT, agent)? {
        if matches!(value, Value::Int(0)) {
            return Err(format!(
                "the agent `{name}` has {} for `{}`, and Gemini CLI refuses that. Take it out, or write 1 or more",
                0,
                key.join(".")
            ));
        }

        fields.push((key.join("."), value));
    }

    Ok(frontmatter::write(&fields, word("instructions").unwrap_or_default()))
}

/// The tools of an agent that does not have all of them.
fn only_tools(agent: &Block) -> Result<Option<Vec<String>>, String> {
    let more = option(agent, NAME, OTHER_TOOLS.name).and_then(texts).unwrap_or_default();

    if agent.field("tools").is_none() && more.is_empty() {
        return Ok(None);
    }

    if let Some(why) = more.iter().find_map(|name| tools::mistake_in(name)) {
        return Err(format!("`{}` of the agent `{}`: {why}", OTHER_TOOLS.name, agent.name));
    }

    let mut all = tools::names(agent.words("tools"));

    // Without this one, it could not use what the setup gives it.
    if agent.listed("skills").next().is_some() {
        all.push(tools::SKILL.to_owned());
    }

    let servers = agent.listed("mcp").map(|server| tools::of_server(&server.name));

    for name in servers.chain(more) {
        if !all.contains(&name) {
            all.push(name);
        }
    }

    Ok(Some(all))
}

pub fn read(scope: Scope, file: &str, left: &mut Vec<(String, String)>) -> Result<Block, String> {
    let document = frontmatter::read(file, &[])?;
    let found = Value::Map(document.fields);

    let word = |key: &str| match get(&found, key).map(Value::as_text) {
        Some(Some(text)) => Ok(Some(text)),
        Some(None) => Err(format!("its `{key}` is no text")),
        None => Ok(None),
    };

    let is_elsewhere =
        ["agent_card_url", "agent_card_json"].iter().any(|key| get(&found, key).is_some());

    if is_elsewhere || word("kind")?.is_some_and(|kind| kind != "local") {
        return Err("it runs somewhere else, and a setup only has agents that run here".to_owned());
    }

    let name = word("name")?.ok_or("it has no `name`, so Gemini CLI refuses it")?;

    let description = word("description")?
        .filter(|text| !text.trim().is_empty())
        .ok_or("it has no `description`, so Gemini CLI refuses it")?;

    let mut fields = vec![field("description", text(description.trim_end()))];
    let mut own = Vec::new();

    let body = document.body.trim_matches('\n');

    if !body.trim().is_empty() {
        fields.push(field("instructions", text(body)));
    }

    // This one says that it has the model of the conversation, like no model at all.
    let model = word("model")?.filter(|model| *model != "inherit");

    fields.extend(model.map(|model| field("model", text(model))));

    if let Some(only) = get(&found, "tools") {
        let names = texts(only).ok_or("its `tools` are no list of names")?;

        if names.is_empty() {
            return Err("its `tools` are empty, and a setup would give it all of them".to_owned());
        }

        if let Some(why) = names.iter().find_map(|name| tools::mistake_in(name)) {
            return Err(why);
        }

        let (words, rest) = tools::words(&names);

        if !words.is_empty() {
            fields.push(field("tools", list(words)));
        }

        if !rest.is_empty() {
            own.push(field(OTHER_TOOLS.name, list(rest)));
        }
    }

    let mut odd = Vec::new();

    own.extend(options::read(scope, &AGENT, &found, &mut odd));

    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what Gemini CLI takes there"));
    }

    for (key, _) in entries(&found) {
        let is_known =
            matches!(key.as_str(), "name" | "description" | "kind" | "model" | "tools" | SERVERS)
                || AGENT.iter().any(|own| own.key == key);

        if !is_known {
            let why = if key == SERVERS { ONLY_FOR_ONE } else { NOTHING };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("agent", name, fields))
}
