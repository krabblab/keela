//! Subagents, each in a file of its own.
//!
//! See <https://geminicli.com/docs/core/subagents#creating-custom-subagents>.

use keela_target::options;
use keela_target::values::{block, entries, field, get, list, option, part, text, texts};
use keela_target::{Block, Refused, Scope, Value, frontmatter};

use crate::describe::NAME;
use crate::options::{AGENT, OTHER_TOOLS, Own};
use crate::tools;

pub const NOTHING: &str = "a setup has nothing for this field of an agent";

/// Its own servers. In a file for one agent, Gemini CLI takes no variable whose name looks like a secret, so Keela gives
/// servers to the settings.
const SERVERS: &str = "mcp_servers";

/// Agents that come with Gemini CLI. Each is there first, and another one with its name is left out.
pub const TAKEN: [&str; 4] = ["browser_agent", "cli_help", "codebase_investigator", "generalist"];

const ONLY_FOR_ONE: &str = "only this agent has them, and a setup gives its servers to everybody. Move them to the settings";

/// The file of an agent. Its skills and its servers are for others to write.
///
/// Gemini CLI refuses the whole file for one value that it does not take.
pub fn write(agent: &Block) -> Result<String, Refused> {
    let Block { name, .. } = agent;
    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    let instructions = word("instructions").unwrap_or_default();

    check_name(name)
        .map_err(|why| format!("Gemini CLI does not take the agent `{name}`: {why}"))?;

    if let Some(found) = placeholder(instructions) {
        return Err(Refused::field(
            "instructions",
            format!(
                "the instructions of the agent `{name}` have `{found}` in them, and Gemini CLI would look for a value for \
                 it and not start the agent. Write it without the `{{` and `}}`"
            ),
        ));
    }

    let description = word("description").filter(|text| !text.trim().is_empty()).ok_or_else(|| {
        Refused::field("description", format!(
            "the agent `{name}` needs a `description`, because Gemini CLI refuses an agent without one"
        ))
    })?;

    let mut fields = vec![
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), text(description)),
    ];

    if let Some(tools) = only_tools(agent)? {
        fields.push(("tools".to_owned(), list(tools)));
    }

    fields.extend(word("model").map(|model| ("model".to_owned(), text(model))));

    for (key, value) in options::write(&AGENT, agent)? {
        if matches!(value, Value::Int(0)) {
            let field = AGENT.iter().find(|own| own.key == key.join(".")).map(Own::field);

            let why = format!(
                "the agent `{name}` has 0 for `{}`, and Gemini CLI refuses that. Take it out, or write 1 or more",
                key.join(".")
            );

            return Err(Refused::Whole { field, why });
        }

        fields.push((key.join("."), value));
    }

    Ok(frontmatter::write(&fields, instructions))
}

fn check_name(name: &str) -> Result<(), &'static str> {
    if name.chars().any(|letter| letter.is_ascii_uppercase()) {
        return Err("its name has a large letter. Write it with small ones");
    }

    if TAKEN.contains(&name) {
        return Err(
            "it has one of its own with this name, and uses that. Give this one another name",
        );
    }

    Ok(())
}

/// A name in `${ }`, for which an agent gets a value when it starts.
fn placeholder(instructions: &str) -> Option<&str> {
    instructions.match_indices("${").find_map(|(at, _)| {
        let end = at + instructions[at..].find('}')?;
        let name = &instructions[at + 2..end];
        let is_name = name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_');

        (is_name && !name.is_empty()).then(|| &instructions[at..=end])
    })
}

/// The tools of an agent that does not have all of them.
fn only_tools(agent: &Block) -> Result<Option<Vec<String>>, Refused> {
    let more = option(agent, NAME, OTHER_TOOLS.name).and_then(texts).unwrap_or_default();

    if agent.field("tools").is_none() && more.is_empty() {
        return Ok(None);
    }

    if let Some(why) = more.iter().find_map(|name| tools::mistake_in(name)) {
        let why = format!("`{}` of the agent `{}`: {why}", OTHER_TOOLS.name, agent.name);

        return Err(Refused::field(OTHER_TOOLS.field(), why));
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

    // One key that it does not know is enough for Gemini CLI to refuse the file.
    let is_known = |key: &str| {
        matches!(key, "name" | "description" | "kind" | "model" | "tools" | "temperature" | SERVERS)
            || AGENT.iter().any(|own| own.key == key)
    };

    if let Some((key, _)) = entries(&found).iter().find(|(key, _)| !is_known(key)) {
        return Err(format!("it has `{key}`, so Gemini CLI refuses it"));
    }

    let name = word("name")?.ok_or("it has no `name`, so Gemini CLI refuses it")?;

    check_name(name)?;

    let description = word("description")?
        .filter(|text| !text.trim().is_empty())
        .ok_or("it has no `description`, so Gemini CLI refuses it")?;

    let mut fields = vec![field("description", text(description.trim_end()))];
    let mut own = Vec::new();

    let body = document.body.trim_matches('\n');

    if let Some(found) = placeholder(body) {
        return Err(format!("it has `{found}` in its instructions, which Gemini CLI fills in"));
    }

    if !body.trim().is_empty() {
        fields.push(field("instructions", text(body)));
    }

    // This one says that it has the model of the conversation, like no model at all.
    let model = word("model")?.filter(|model| *model != "inherit");

    fields.extend(model.map(|model| field("model", text(model))));

    if let Some(only) = get(&found, "tools") {
        let names = texts(only).ok_or("its `tools` are no list of names")?;

        if let Some(why) = names.iter().find_map(|name| tools::mistake_in(name)) {
            return Err(why);
        }

        let (words, rest) = tools::words(&names);

        // An empty list says that it has no tools at all.
        if !words.is_empty() || rest.is_empty() {
            fields.push(field("tools", list(words)));
        }

        if !rest.is_empty() {
            own.push(field(OTHER_TOOLS.name, list(rest)));
        }
    }

    let mut odd = Vec::new();

    own.extend(options::read(scope, &AGENT, &found, &mut odd));

    let is_zero = |own: &&Own| matches!(get(&found, own.key), Some(Value::Int(0)));
    let zero = AGENT.iter().find(is_zero).map(|own| own.key);

    if let Some(key) = odd.first().map(|(key, _)| key.as_str()).or(zero) {
        return Err(format!("its `{key}` is not what Gemini CLI takes there"));
    }

    for (key, why) in [("temperature", NOTHING), (SERVERS, ONLY_FOR_ONE)] {
        if get(&found, key).is_some() {
            left.push((key.to_owned(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("agent", name, fields))
}
