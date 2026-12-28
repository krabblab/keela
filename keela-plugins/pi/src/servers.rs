//! MCP servers, in a file of their own.
//!
//! See <https://docs.earendil.com/pi/latest/mcp>.

use keela_target::values::{block, entries, field, get, list, option, part, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value, options};

use crate::describe::NAME;
use crate::options::{DIRECT_TOOLS, HIDDEN_TOOLS, SERVER};
use crate::variables;

/// Where the servers stand in the file.
pub const KEY: &str = "mcpServers";

pub const NOTHING: &str = "a setup has nothing for this part of a server";
const SIGN_IN: &str = "it says how Pi signs in there, and a setup has nothing for it";

/// How single tools of a server reach the model.
const TOOLS: &str = "toolExposure";
const DIRECT: &str = "direct";
const HIDDEN: &str = "hidden";

const BOTH_WITH_STARS: &str =
    "both have a name with `*`, and then nobody can say which of them counts for a tool";

/// Whether Pi takes the first of two servers for both, because the names of its tools have `_` for `-`. See
/// <https://docs.earendil.com/pi/latest/mcp#configuration-rules>.
pub fn is_same(one: &str, other: &str) -> bool {
    one.replace('-', "_") == other.replace('-', "_")
}

/// The entry of a server.
pub fn write(scope: Scope, server: &Block) -> Result<Value, Refused> {
    let Block { name, .. } = server;

    let map = |name: &str| {
        let value = &server.field(name)?.value;

        (!entries(value).is_empty()).then(|| variables::write(scope, value))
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

    if option(server, NAME, "timeout") == Some(&Value::Int(0)) {
        return Err(Refused::field(
            "pi.timeout",
            format!(
                "the server `{name}` has 0 seconds to answer, and Pi leaves out such a server. Give it more, or take \
                 `timeout` out"
            ),
        ));
    }

    for (key, one) in options::write(&SERVER, server)? {
        add(&key.join("."), one);
    }

    if let Some(tools) = tools(server)? {
        add(TOOLS, tools);
    }

    Ok(Value::Map(value))
}

fn tools(server: &Block) -> Result<Option<Value>, Refused> {
    let of =
        |own: &options::Own| Ok::<_, Refused>(own.of(server)?.and_then(texts).unwrap_or_default());

    let (hidden, direct) = (of(&HIDDEN_TOOLS)?, of(&DIRECT_TOOLS)?);

    if let Some(tool) = hidden.iter().find(|tool| direct.contains(tool)) {
        let why = format!(
            "{tool:?} is in `{}` and in `{}`. Take it out of one of them",
            HIDDEN_TOOLS.name, DIRECT_TOOLS.name
        );

        return Err(Refused::field(DIRECT_TOOLS.field(), why));
    }

    check_stars(&hidden, &direct).map_err(|why| {
        let why = format!("`{}` and `{}`: {why}", HIDDEN_TOOLS.name, DIRECT_TOOLS.name);

        Refused::field(DIRECT_TOOLS.field(), why)
    })?;

    let all = hidden.into_iter().map(|tool| (tool, text(HIDDEN)));

    let all: Vec<_> = all.chain(direct.into_iter().map(|tool| (tool, text(DIRECT)))).collect();

    Ok((!all.is_empty()).then_some(Value::Map(all)))
}

/// A whole name counts more than one with a star, and of those the first one in the file, whose order is not for sure.
fn check_stars(hidden: &[String], direct: &[String]) -> Result<(), String> {
    let has_star = |tools: &[String]| tools.iter().any(|tool| tool.contains('*'));

    if has_star(hidden) && has_star(direct) { Err(BOTH_WITH_STARS.to_owned()) } else { Ok(()) }
}

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
pub fn read(
    scope: Scope,
    name: &str,
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let word = |key: &str| get(server, key).and_then(Value::as_text);

    let (mut fields, known) = match (word("command"), word("url"), word("type")) {
        (Some(_), Some(_), _) => {
            return Err(
                "it has a `command` and an address, and Pi only uses the address. Take one out"
                    .to_owned(),
            );
        }

        (Some(command), None, None | Some("stdio")) => {
            let arguments = match get(server, "args") {
                Some(arguments) => texts(arguments).ok_or("its `args` are no list of texts")?,
                None => Vec::new(),
            };

            let run = [vec![command.to_owned()], arguments].concat();
            let mut fields = vec![field("run", list(run))];

            fields.extend(values(server, "env", "environment")?);

            (fields, ["command", "args", "env", "type"])
        }

        (None, Some(url), None | Some("http" | "streamable-http")) => {
            let mut fields = vec![field("url", text(url))];

            fields.extend(values(server, "headers", "headers")?);

            (fields, ["url", "headers", "type", ""])
        }

        (None, None, None) if scope == Scope::Project => {
            return Err(
                "it changes a server that each person has for themselves, and a setup has nothing for that"
                    .to_owned(),
            );
        }

        _ => return Err("it is no server that Pi can start or reach".to_owned()),
    };

    let mut odd = Vec::new();
    let mut own = options::read(scope, &SERVER, server, &mut odd);

    if get(server, "timeout") == Some(&Value::Int(0)) {
        odd.push(("timeout".to_owned(), String::new()));
    }

    // Pi refuses the whole server for one of these, and without it, the server would be there.
    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what a setup has for it"));
    }

    own.extend(shown_tools(server)?);

    for (key, _) in entries(server) {
        let is_read = known.contains(&key.as_str())
            || key == TOOLS
            || SERVER.iter().any(|own| own.key == key);

        if !is_read {
            let why = match key.as_str() {
                "oauth" | "auth" => SIGN_IN,
                "cwd" => "a setup cannot say in which folder a server starts",
                _ => NOTHING,
            };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

/// The options for single tools. Without all of them, the model could have more than before.
fn shown_tools(server: &Value) -> Result<Vec<Field>, String> {
    let Some(all) = get(server, TOOLS) else {
        return Ok(Vec::new());
    };

    let Value::Map(all) = all else {
        return Err(format!("its `{TOOLS}` has no names of tools"));
    };

    let of = |wanted: &str| {
        let found = all.iter().filter(|(_, exposure)| exposure.as_text() == Some(wanted));

        found.map(|(tool, _)| tool.clone()).collect::<Vec<_>>()
    };

    let (hidden, direct) = (of(HIDDEN), of(DIRECT));

    if hidden.len() + direct.len() < all.len() {
        return Err(format!(
            "its `{TOOLS}` has another word than `{DIRECT}` or `{HIDDEN}`, and a setup only has these for single tools"
        ));
    }

    check_stars(&hidden, &direct)
        .map_err(|why| format!("in its `{TOOLS}`, `{DIRECT}` and `{HIDDEN}`: {why}"))?;

    let options = [(DIRECT_TOOLS, direct), (HIDDEN_TOOLS, hidden)].into_iter();

    Ok(options
        .filter(|(_, tools)| !tools.is_empty())
        .map(|(own, tools)| field(own.name, list(tools)))
        .collect())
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
