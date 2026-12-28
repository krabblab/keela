//! MCP servers.
//!
//! See <https://hermes-agent.nousresearch.com/docs/reference/mcp-config-reference>.

use std::collections::BTreeSet;

use keela_target::values::{block, entries, field, get, list, option, part, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value, options};

use crate::describe::NAME;
use crate::options::{HIDDEN_TOOLS, SERVER, TOOLS};
use crate::variables;

/// Where the servers stand in the file.
pub const KEY: &str = "mcp_servers";

pub const NOTHING: &str = "a setup has nothing for this part of a server";
const SIGN_IN: &str = "it says how Hermes signs in there, and a setup has nothing for it";

/// The entry of a server.
pub fn write(server: &Block) -> Result<Value, Refused> {
    let map = |name: &str| {
        let value = &server.field(name)?.value;

        (!entries(value).is_empty()).then(|| value.clone())
    };

    let mut value = Vec::new();
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    let (more, key) = if let Some(url) = server.field("url") {
        add("url", url.value.clone());

        (map("headers"), "headers")
    } else {
        let mut words = server.words("run").map(str::to_owned);

        add("command", text(words.next().unwrap_or_default()));
        add("args", list(words));

        (map("environment"), "env")
    };

    if let Some(more) = more {
        add(key, more);
    }

    let hidden = option(server, NAME, HIDDEN_TOOLS.name).and_then(texts).unwrap_or_default();

    for (key, one) in options::write(&SERVER, server)? {
        let one =
            if key.join(".") == TOOLS.key { without(&server.name, &one, &hidden)? } else { one };

        put(&mut value, &key, one);
    }

    Ok(Value::Map(value))
}

/// The tools that a model gets. Hermes does not look at the hidden ones as soon as there are others by name.
fn without(server: &str, tools: &Value, hidden: &[String]) -> Result<Value, Refused> {
    let tools = texts(tools).unwrap_or_default();

    if !hidden.is_empty() && tools.iter().chain(hidden).any(|tool| tool.contains(['*', '?', '['])) {
        let why = format!(
            "the server `{server}` has `{}` and `{}`, and a `*` in one of them. Hermes only looks at `{0}` then. Name \
             each tool, or take one of the two out",
            TOOLS.name, HIDDEN_TOOLS.name
        );

        return Err(Refused::field(HIDDEN_TOOLS.field(), why));
    }

    Ok(list(tools.into_iter().filter(|tool| !hidden.contains(tool))))
}

/// Puts a value behind the names that lead to it.
fn put(entries: &mut Vec<(String, Value)>, key: &[String], value: Value) {
    let [first, rest @ ..] = key else { return };

    if rest.is_empty() {
        entries.push((first.clone(), value));
        return;
    }

    if !entries.iter().any(|(name, _)| name == first) {
        entries.push((first.clone(), Value::Map(Vec::new())));
    }

    if let Some((_, Value::Map(inner))) = entries.iter_mut().find(|(name, _)| name == first) {
        put(inner, rest, value);
    }
}

/// Reads one server, with the variables that are not from Keela. What it has beside a block goes to `left`, as its key and the reason.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(
    name: &str,
    server: &Value,
    others: &BTreeSet<String>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let word = |key: &str| get(server, key).and_then(Value::as_text);

    let (mut fields, known) = match (word("command"), word("url")) {
        (Some(_), Some(_)) => {
            return Err("it has a `command` and an address. Take one out".to_owned());
        }

        (Some(command), None) => {
            let arguments = match get(server, "args") {
                Some(arguments) => texts(arguments).ok_or("its `args` are no list of texts")?,
                None => Vec::new(),
            };

            let run = list([vec![command.to_owned()], arguments].concat());
            let mut fields = vec![field("run", variables::read_plain(&run)?)];

            fields.extend(values(server, "env", "environment", others)?);

            (fields, ["command", "args", "env"])
        }

        (None, Some(_)) if word("transport") == Some("sse") => {
            return Err(
                "it answers in the older way `sse`, which a setup does not have. If the server can do without, take its \
                 `transport` out, and export again"
                    .to_owned(),
            );
        }

        (None, Some(url)) => {
            let mut fields = vec![field("url", variables::read_plain(&text(url))?)];

            fields.extend(values(server, "headers", "headers", others)?);

            (fields, ["url", "headers", "transport"])
        }

        _ => return Err("it is no server that Hermes can start or reach".to_owned()),
    };

    // One name alone can stand there without a list.
    let server = &with_lists(server);

    let mut odd = Vec::new();
    let mut own = Vec::new();

    for one in options::read(Scope::Home, &SERVER, server, &mut odd) {
        own.push(field(&one.name, variables::read_plain(&one.value)?));
    }

    // Without one of these, a model could have more tools than before.
    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what a setup has for it"));
    }

    // With both, Hermes only looks at the first one, and a setup at both.
    if own.iter().any(|one| one.name == TOOLS.name)
        && let Some(at) = own.iter().position(|one| one.name == HIDDEN_TOOLS.name)
    {
        own.remove(at);

        left.push((
            HIDDEN_TOOLS.key.to_owned(),
            format!("Hermes does not look at it beside `{}`", TOOLS.key),
        ));
    }

    for (key, value) in entries(server) {
        let inner = format!("{key}.");

        // The parts of a filter, one by one.
        if SERVER.iter().any(|own| own.key.starts_with(&inner)) {
            let others = entries(value).iter().map(|(part, _)| format!("{inner}{part}"));

            left.extend(
                others
                    .filter(|part| !SERVER.iter().any(|own| own.key == part))
                    .map(|part| (part, NOTHING.to_owned())),
            );

            continue;
        }

        if known.contains(&key.as_str()) || SERVER.iter().any(|own| own.key == key) {
            continue;
        }

        let why = match key.as_str() {
            "auth" | "client_cert" | "client_key" => SIGN_IN,
            _ => NOTHING,
        };

        left.push((key.clone(), why.to_owned()));
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

fn with_lists(server: &Value) -> Value {
    let listed = |(key, value): &(String, Value)| {
        let value = match value {
            Value::Text(one) if ["include", "exclude"].contains(&key.as_str()) => {
                list([one.clone()])
            }

            other => other.clone(),
        };

        (key.clone(), value)
    };

    let whole = entries(server).iter().map(|(key, value)| match value {
        Value::Map(inner) if key == "tools" => {
            (key.clone(), Value::Map(inner.iter().map(listed).collect()))
        }

        other => (key.clone(), other.clone()),
    });

    Value::Map(whole.collect())
}

fn values(
    server: &Value,
    key: &str,
    name: &str,
    others: &BTreeSet<String>,
) -> Result<Option<Field>, String> {
    let Some(value) = get(server, key) else {
        return Ok(None);
    };

    let Value::Map(found) = value else {
        return Err(format!("its `{key}` has no names"));
    };

    let entry = |(name, value): &(String, Value)| {
        let text =
            value.as_text().ok_or_else(|| format!("its `{key}` has a value that is no text"))?;

        let value = variables::read(text, others)
            .map_err(|why| format!("`{name}` in its `{key}`: {why}"))?;

        Ok::<_, String>((name.clone(), value))
    };

    let found = found.iter().map(entry).collect::<Result<Vec<_>, _>>()?;

    Ok((!found.is_empty()).then(|| field(name, Value::Map(found))))
}
