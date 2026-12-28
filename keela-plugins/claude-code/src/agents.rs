//! Subagents, each in a file of its own.
//!
//! See <https://code.claude.com/docs/en/sub-agents#write-subagent-files>.

use keela_target::{Block, Refused, Value, frontmatter};

use crate::describe::NAME;
use crate::options::{self, AGENT, HINTS};
use crate::values::{block, entries, field, get, list, option_texts, part, text, texts};
use crate::{hooks, tools};

/// The file of an agent. The files of what it needs are for others to write.
pub fn write(agent: &Block) -> Result<String, Refused> {
    let Block { name, .. } = agent;
    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    let description = word("description").filter(|text| !text.trim().is_empty()).ok_or_else(|| {
        Refused::field("description", format!("the agent `{name}` needs a `description`, because Claude Code skips an agent without one"))
    })?;

    let mut fields = vec![
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), text(description)),
    ];

    if let Some(tools) = only_tools(agent)? {
        fields.push(("tools".to_owned(), text(tools.join(", "))));
    }

    fields.extend(word("model").map(|model| ("model".to_owned(), text(model))));
    fields.extend(options::write(&AGENT, agent));

    // Each server is in the file for all of them, because this one cannot get a secret.
    let servers: Vec<_> = agent.listed("mcp").map(|server| server.name.clone()).collect();

    if !servers.is_empty() {
        fields.push(("mcpServers".to_owned(), list(servers)));
    }

    fields.extend(hooks::write_all(agent)?.map(|hooks| ("hooks".to_owned(), hooks)));

    Ok(frontmatter::write(&fields, word("instructions").unwrap_or_default()))
}

/// The tools of an agent that does not have all of them.
fn only_tools(agent: &Block) -> Result<Option<Vec<String>>, Refused> {
    let more = option_texts(agent, "other_tools");

    if agent.field("tools").is_none() && more.is_empty() {
        return Ok(None);
    }

    let mut tools = tools::names(agent.words("tools"));

    // The list also has to name what else the setup gives to the agent, or it could not use it.
    if agent.listed("skills").next().is_some() {
        tools.push("Skill".to_owned());
    }

    let others: Vec<_> = agent.listed("agents").map(|agent| agent.name.as_str()).collect();

    if !others.is_empty() {
        tools.push(format!("Agent({})", others.join(", ")));
    }

    tools.extend(agent.listed("mcp").map(|server| format!("mcp__{}__*", server.name)));
    tools.extend(more);

    let mut seen = Vec::new();

    for tool in tools {
        if !seen.contains(&tool) {
            seen.push(tool);
        }
    }

    if seen.is_empty() {
        return Err(Refused::field(
            "tools",
            format!(
                "the agent `{}` has no tools, and Claude Code does not start one like that. Give it at least one",
                agent.name
            ),
        ));
    }

    Ok(Some(seen))
}

pub const NOTHING: &str = "a setup has nothing for this field of an agent";

/// Reads one agent, and its hooks, which need names from somebody who knows the others. `servers` are those that
/// an agent can name.
pub fn read(
    file: &str,
    servers: &[Block],
    left: &mut Vec<(String, String)>,
) -> Result<(Block, Vec<Block>), String> {
    let document = frontmatter::read(file, &HINTS)?;
    let found = Value::Map(document.fields);

    let word = |key: &str| match get(&found, key).map(Value::as_text) {
        Some(Some(text)) => Ok(Some(text)),
        Some(None) => Err(format!("its `{key}` is no text")),
        None => Ok(None),
    };

    // Claude Code takes such a file for a note beside the agents.
    let name = word("name")?.ok_or("it has no `name`, so it is no agent")?;

    let description =
        word("description")?.ok_or("it has no `description`, so Claude Code skips it")?;

    let mut fields = vec![field("description", text(description.trim_end()))];
    let mut own = Vec::new();
    let mut odd = Vec::new();

    let body = document.body.trim_matches('\n');

    if !body.is_empty() {
        fields.push(field("instructions", text(body)));
    }

    fields.extend(word("model")?.map(|model| field("model", text(model))));

    let mut only = None;

    if let Some(tools) = get(&found, "tools") {
        let names = match tools {
            Value::Text(text) => tools::split(text, false),
            tools => texts(tools).ok_or("its `tools` are no list of names")?,
        };

        // Without a limit it would have all of them.
        if names.is_empty() {
            return Err("its `tools` are empty".to_owned());
        }

        only = Some(names.clone());

        let (words, rest) = tools::words(names);

        if !words.is_empty() {
            fields.push(field("tools", list(words)));
        }

        if !rest.is_empty() {
            own.push(field("other_tools", list(rest)));
        }
    }

    if let Some(named) = get(&found, "mcpServers") {
        let items = match named {
            Value::List(items) => items.as_slice(),

            _ => {
                left.push(("`mcpServers`".to_owned(), "it is no list of servers".to_owned()));

                &[]
            }
        };

        // A setup gives an agent all tools of its servers.
        let has_all = |name: &str| {
            let all = [format!("mcp__{name}"), format!("mcp__{name}__*")];

            only.as_ref().is_none_or(|only| only.iter().any(|tool| all.contains(tool)))
        };

        let mut used = Vec::new();

        for item in items {
            match item.as_text().map(|name| (name, servers.iter().find(|one| one.name == name))) {
                Some((name, Some(_))) if !has_all(name) => left.push((
                    format!("`mcpServers`, `{name}`"),
                    format!(
                        "its `tools` do not have `mcp__{name}__*`, and a setup would give it all tools of the server"
                    ),
                )),

                Some((_, Some(server))) => used.push(Value::Block(server.clone())),

                Some((name, None)) => left.push((
                    format!("`mcpServers`, `{name}`"),
                    "no server with this name is in the setup".to_owned(),
                )),

                None => left.push((
                    "`mcpServers`".to_owned(),
                    "a setup has no server that only one agent sees. Move it to the others"
                        .to_owned(),
                )),
            }
        }

        if !used.is_empty() {
            fields.push(field("mcp", Value::List(used)));
        }
    }

    let mut skipped = Vec::new();
    let hooks = get(&found, "hooks").map(|hooks| hooks::read(hooks, &mut skipped));

    left.extend(skipped.into_iter().map(|(what, why)| (format!("`hooks`, {what}"), why)));

    own.extend(options::read(&AGENT, &found, &mut odd));

    for (key, _) in entries(&found) {
        let is_known = matches!(
            key.as_str(),
            "name" | "description" | "model" | "tools" | "mcpServers" | "hooks"
        ) || AGENT.iter().any(|own| own.key == key);

        if !is_known {
            left.push((format!("`{key}`"), NOTHING.to_owned()));
        }
    }

    // Without what takes something away, the agent could do more than before.
    if let Some(key) =
        odd.iter().find(|key| matches!(key.as_str(), "disallowedTools" | "permissionMode"))
    {
        return Err(format!("its `{key}` is not what Claude Code takes there"));
    }

    for key in odd {
        left.push((format!("`{key}`"), "it is not what Claude Code takes there".to_owned()));
    }

    fields.extend(part(NAME, own));

    Ok((block("agent", name, fields), hooks.unwrap_or_default()))
}
