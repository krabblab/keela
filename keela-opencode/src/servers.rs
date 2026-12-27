//! MCP servers, in the configuration.
//!
//! See <https://opencode.ai/docs/mcp-servers>.

use keela_target::values::{block, entries, field, get, list, part, text, texts};
use keela_target::{Block, Scope, Value};

use crate::config::{look_at, with_secrets, with_variables};
use crate::describe::NAME;
use crate::options::SERVER;

/// Names of servers whose tools would be called like something that OpenCode has itself. Rules could not tell them
/// apart, because a tool is the name of its server, a `_`, and its own name there.
const RESERVED: [&str; 3] = ["external", "generate", "opencode"];

const LOCAL: &str = "local";
const REMOTE: &str = "remote";

pub const NOTHING: &str = "a setup has nothing for this part of a server";

/// The entry of a server.
///
/// People commit the file of a project, and OpenCode fills in `{env:NAME}` there itself. So no secret goes into it,
/// only the name. The file of a person gets the value.
pub fn write(scope: Scope, server: &Block) -> Result<Value, String> {
    let Block { name, .. } = server;

    if RESERVED.contains(&name.as_str()) {
        return Err(format!(
            "OpenCode has tools of its own that begin with `{name}_`, and a rule for the server `{name}` would \
             count for them too. Give it another name"
        ));
    }

    let map = |name: &str| {
        let found = server.field(name).map(|field| entries(&field.value)).unwrap_or_default();

        let filled = |value: &Value| match scope {
            Scope::Project => with_variables(value),
            Scope::Home => value.clone(),
        };

        let found: Vec<_> = found.iter().map(|(key, value)| (key.clone(), filled(value))).collect();

        (!found.is_empty()).then_some(Value::Map(found))
    };

    let mut value = Vec::new();
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    let (more, key) = if let Some(url) = server.field("url") {
        add("type", text(REMOTE));
        add("url", url.value.clone());

        (map("headers"), "headers")
    } else {
        add("type", text(LOCAL));
        add("command", list(server.words("run").map(str::to_owned)));

        (map("environment"), "environment")
    };

    if let Some(more) = more {
        add(key, more);
    }

    for (key, one) in keela_target::options::write(scope, &SERVER, server)? {
        add(&key.join("."), one);
    }

    let value = Value::Map(value);

    look_at(&value, true).map_err(|why| format!("the server `{name}`: {why}"))?;

    Ok(value)
}

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
pub fn read(
    scope: Scope,
    name: &str,
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    if RESERVED.contains(&name) {
        return Err("OpenCode has tools of its own that begin with this name and a `_`".to_owned());
    }

    if get(server, "enabled").is_some() {
        return Err(
            "it is in the form of OpenCode 1, with `enabled` instead of `disabled`".to_owned()
        );
    }

    look_at(server, true)?;

    let word = |key: &str| get(server, key).and_then(Value::as_text);

    let (mut fields, known) = match (word("type"), get(server, "command"), word("url")) {
        (Some(LOCAL), Some(command), _) => {
            let run = texts(command)
                .filter(|run| !run.is_empty())
                .ok_or("its `command` is no list of texts")?;

            let mut fields = vec![field("run", list(run))];

            fields.extend(variables(server, "environment")?);

            (fields, ["type", "command", "environment"])
        }

        (Some(REMOTE), _, Some(url)) => {
            let mut fields = vec![field("url", text(url))];

            fields.extend(variables(server, "headers")?);

            (fields, ["type", "url", "headers"])
        }

        _ => return Err("it is no server that OpenCode can start or reach".to_owned()),
    };

    let own = keela_target::options::read(scope, &SERVER, server, left);

    // Somebody turned it off, and it would be on again.
    if left.iter().any(|(key, _)| key == "disabled") {
        return Err("its `disabled` is not what OpenCode takes there".to_owned());
    }

    for (key, _) in entries(server) {
        let is_read = known.contains(&key.as_str()) || SERVER.iter().any(|own| own.key == key);

        if !is_read {
            let why = match key.as_str() {
                "oauth" | "identity" => {
                    "it says how OpenCode signs in there, and can have a secret or run a command"
                }

                "cwd" => "a setup cannot say in which folder a server starts",
                _ => NOTHING,
            };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

fn variables(server: &Value, key: &str) -> Result<Option<keela_target::Field>, String> {
    let Some(value) = get(server, key) else {
        return Ok(None);
    };

    let Value::Map(found) = value else {
        return Err(format!("its `{key}` has no names"));
    };

    let entry =
        |(name, value): &(String, Value)| Some((name.clone(), with_secrets(value.as_text()?)));

    let found: Vec<_> = found
        .iter()
        .map(entry)
        .collect::<Option<_>>()
        .ok_or_else(|| format!("its `{key}` has a value that is no text"))?;

    Ok((!found.is_empty()).then(|| field(key, Value::Map(found))))
}
