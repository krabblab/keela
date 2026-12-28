//! MCP servers, in the file for a project or in the one of a person.
//!
//! See <https://code.claude.com/docs/en/mcp#mcp-installation-scopes>.

use keela_target::{Block, Refused, Scope, Value};

use crate::values::{
    block, entries, field, from_json, get, list, text, texts, with_secrets, with_variables,
};

/// Variables that Claude Code never sends to a server elsewhere, so a header with one is empty there. These are
/// the ones that <https://code.claude.com/docs/en/mcp#credential-variables-that-read-as-empty> names.
const NEVER_SENT: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "AWS_BEARER_TOKEN_BEDROCK",
    "HTTPS_PROXY",
    "NPM_TOKEN",
];

/// Names of servers that Claude Code has itself. It skips another one with such a name. See
/// <https://code.claude.com/docs/en/mcp#configuration-warnings>.
const RESERVED: [&str; 3] = ["workspace", "claude-in-chrome", "computer-use"];

/// The entry of a server.
///
/// People commit the file of a project, and Claude Code fills in `${NAME}` there itself. So no secret goes into
/// it, only the name. The file of a person gets the value.
pub fn write(scope: Scope, server: &Block) -> Result<Value, Refused> {
    if RESERVED.contains(&server.name.as_str()) {
        return Err(Refused::from(format!(
            "Claude Code has a server `{}` of its own, and skips another one. Give it another name",
            server.name
        )));
    }

    let filled = |value: &Value| match scope {
        Scope::Project => with_variables(value),
        Scope::Home => value.clone(),
    };

    let map = |name: &str| {
        let found = server.field(name).map(|field| entries(&field.value)).unwrap_or_default();
        let found: Vec<_> = found.iter().map(|(key, value)| (key.clone(), filled(value))).collect();

        (!found.is_empty()).then_some(Value::Map(found))
    };

    let mut value = Vec::new();

    if let Some(url) = server.field("url") {
        if scope == Scope::Project {
            look_at_headers(server)?;
        }

        value.push(("type".to_owned(), text("http")));
        value.push(("url".to_owned(), url.value.clone()));
        value.extend(map("headers").map(|headers| ("headers".to_owned(), headers)));
    } else {
        let mut words = server.words("run").map(str::to_owned);

        value.push(("command".to_owned(), text(words.next().unwrap_or_default())));
        value.push(("args".to_owned(), list(words)));
        value.extend(map("environment").map(|variables| ("env".to_owned(), variables)));
    }

    Ok(Value::Map(value))
}

fn look_at_headers(server: &Block) -> Result<(), Refused> {
    let headers = server.field("headers").map(|field| entries(&field.value)).unwrap_or_default();

    for (_, value) in headers {
        let shown = with_variables(value);
        let shown = shown.as_text().unwrap_or_default();

        if let Some(name) = NEVER_SENT.iter().find(|name| shown.contains(&format!("${{{name}}}"))) {
            return Err(Refused::field(
                "headers",
                format!(
                    "Claude Code never sends `{name}` to a server, so `{}` would get an empty header. Give the \
                     secret another name",
                    server.name
                ),
            ));
        }
    }

    Ok(())
}

pub const NOTHING: &str = "a setup has nothing for this part of a server";

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
pub fn read(
    name: &str,
    json: &serde_json::Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    if RESERVED.contains(&name) {
        return Err("Claude Code has a server with this name itself, and skips this one".to_owned());
    }

    let server = from_json(json).ok_or("it has a `null`, which says nothing")?;
    let kind = get(&server, "type").and_then(Value::as_text);
    let word = |key: &str| get(&server, key).and_then(Value::as_text);

    let (fields, known) = match (kind, word("command"), word("url")) {
        // Without a type, it is one that starts here.
        (None | Some("stdio"), Some(command), _) => {
            let arguments = match get(&server, "args") {
                Some(arguments) => texts(arguments).ok_or("its `args` are no list of texts")?,
                None => Vec::new(),
            };

            let run = [vec![command.to_owned()], arguments].concat();
            let mut fields = vec![field("run", list(run))];

            fields.extend(variables(&server, "env")?.map(|map| field("environment", map)));

            (fields, ["type", "command", "args", "env"].as_slice())
        }

        (Some("http" | "streamable-http"), _, Some(url)) => {
            let mut fields = vec![field("url", text(url))];

            fields.extend(variables(&server, "headers")?.map(|map| field("headers", map)));

            (fields, ["type", "url", "headers"].as_slice())
        }

        (Some(kind @ ("sse" | "ws")), ..) => {
            return Err(format!(
                "it is of the type `{kind}`, and a setup only has `http` for a server elsewhere"
            ));
        }

        _ => return Err("it is no server that Claude Code can start or reach".to_owned()),
    };

    for (key, _) in entries(&server).iter().filter(|(key, _)| !known.contains(&key.as_str())) {
        let why = match key.as_str() {
            "headersHelper" => "it runs a command, and a setup only has those of hooks and servers",
            "oauth" => "it says how Claude Code signs in there, and can have a secret",
            _ => NOTHING,
        };

        left.push((key.clone(), why.to_owned()));
    }

    let has_default = |text: &str| text.contains("${") && text.contains(":-");

    if json.to_string().split('"').any(has_default) {
        left.push((
            "${...:-...}".to_owned(),
            "what stands behind `:-` for a missing variable can get lost".to_owned(),
        ));
    }

    Ok(block("mcp", name, fields))
}

fn variables(server: &Value, key: &str) -> Result<Option<Value>, String> {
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

    Ok((!found.is_empty()).then_some(Value::Map(found)))
}
