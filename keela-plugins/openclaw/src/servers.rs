//! MCP servers.
//!
//! See <https://docs.openclaw.ai/cli/mcp/transports>.

use keela_target::values::{block, entries, field, get, list, part, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value, options};

use crate::describe::NAME;
use crate::options::{Own, SERVER};
use crate::variables;

/// Where the servers stand in the file.
pub const KEY: [&str; 2] = ["mcp", "servers"];

pub const NOTHING: &str = "a setup has nothing for this part of a server";
const SIGN_IN: &str = "it says how OpenClaw signs in there, and a setup has nothing for it";

/// How a server with an address answers. Without it, OpenClaw takes `sse`, the older way.
const TRANSPORT: &str = "transport";
const HTTP: &str = "streamable-http";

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

        add(TRANSPORT, text(HTTP));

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

    for (key, one) in options::write(&SERVER, server)? {
        // OpenClaw would refuse its whole file.
        if matches!(&one, Value::Int(0)) || matches!(&one, Value::List(all) if all.is_empty()) {
            let own = SERVER.iter().find(|own| own.key == key.join("."));

            let why = format!(
                "the server `{}` has an empty list or a 0 for `{}`, which OpenClaw refuses. Take it out",
                server.name,
                own.map_or("", |own| own.name)
            );

            return Err(Refused::Whole { field: own.map(Own::field), why });
        }

        put(&mut value, &key, one);
    }

    Ok(Value::Map(value))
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

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(name: &str, server: &Value, left: &mut Vec<(String, String)>) -> Result<Block, String> {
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

            fields.extend(values(server, "env", "environment")?);

            (fields, ["command", "args", "env"])
        }

        (None, Some(_)) if word(TRANSPORT) != Some(HTTP) => {
            return Err(format!(
                "it answers in the older way `sse`, and a setup only has servers with `{HTTP}`. If it can do that, write it as \
                 its `{TRANSPORT}`, and export again"
            ));
        }

        (None, Some(url)) => {
            let mut fields = vec![field("url", variables::read_plain(&text(url))?)];

            fields.extend(values(server, "headers", "headers")?);

            (fields, ["url", "headers", TRANSPORT])
        }

        _ => return Err("it is no server that OpenClaw can start or reach".to_owned()),
    };

    let mut odd = Vec::new();
    let mut own = Vec::new();

    for one in options::read(Scope::Home, &SERVER, server, &mut odd) {
        own.push(field(&one.name, variables::read_plain(&one.value)?));
    }

    // Without one of these, a model could have more tools than before.
    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what a setup has for it"));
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
            "oauth" | "auth" => SIGN_IN,
            "cwd" => "a setup cannot say in which folder a server starts",
            _ => NOTHING,
        };

        left.push((key.clone(), why.to_owned()));
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

fn values(server: &Value, key: &str, name: &str) -> Result<Option<Field>, String> {
    let Some(value) = get(server, key) else {
        return Ok(None);
    };

    let Value::Map(found) = value else {
        return Err(format!("its `{key}` has no names"));
    };

    let entry = |(name, value): &(String, Value)| {
        let text =
            value.as_text().ok_or_else(|| format!("its `{key}` has a value that is no text"))?;

        let value =
            variables::read(text).map_err(|why| format!("`{name}` in its `{key}`: {why}"))?;

        Ok::<_, String>((name.clone(), value))
    };

    let found = found.iter().map(entry).collect::<Result<Vec<_>, _>>()?;

    Ok((!found.is_empty()).then(|| field(name, Value::Map(found))))
}
