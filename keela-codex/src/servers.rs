//! MCP servers, in the configuration or in a profile.
//!
//! See <https://learn.chatgpt.com/docs/extend/mcp>.

use keela_target::values::{block, entries, field, get, list, part, text, texts};
use keela_target::{Block, Part, Scope, Value};

use crate::describe::NAME;
use crate::options::{self, SERVER};

const AUTHORIZATION: &str = "Authorization";
const BEARER: &str = "Bearer ";

pub const NOTHING: &str = "a setup has nothing for this part of a server";
const HELPER: &str = "it runs a command, and a setup only has those of hooks and servers";
const SIGN_IN: &str = "it says how Codex signs in there, and can have a secret or run a command";
const ELSEWHERE: &str = "it says on which computer the server runs, and a setup has nothing for it";

/// The name of the one secret that a value is, or nothing when it is more or less than that.
fn only_secret(value: &Value) -> Option<&str> {
    match value {
        Value::Secret(parts) => match parts.as_slice() {
            [Part::Secret(name)] => Some(name),
            _ => None,
        },

        _ => None,
    }
}

/// The name of the secret behind `Bearer`, which Codex adds itself.
fn bearer(header: &str, value: &Value) -> Option<String> {
    let Value::Secret(parts) = value else {
        return None;
    };

    match parts.as_slice() {
        [Part::Text(before), Part::Secret(name)]
            if header.eq_ignore_ascii_case(AUTHORIZATION) && before == BEARER =>
        {
            Some(name.clone())
        }

        _ => None,
    }
}

/// The entry of a server.
///
/// Codex takes most secrets by the name of a variable, so only the name goes into the file, also at home. What
/// it cannot take like that is written as it is, and never in a project, whose file people commit.
pub fn write(scope: Scope, server: &Block) -> Result<Value, String> {
    let map =
        |name: &str| server.field(name).map(|field| entries(&field.value)).unwrap_or_default();

    let mut value = Vec::new();
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    if let Some(url) = server.field("url") {
        add("url", url.value.clone());

        let mut texts = Vec::new();
        let mut names = Vec::new();

        for (header, value) in map("headers") {
            if let Some(name) = bearer(header, value) {
                add("bearer_token_env_var", text(name));
            } else if let Some(name) = only_secret(value) {
                names.push((header.clone(), text(name)));
            } else if scope == Scope::Project && matches!(value, Value::Secret(_)) {
                return Err(format!(
                    "the header `{header}` of the server `{}` has more than a secret in it, and in a project Codex \
                     only takes a whole header by its name. Make all of it the secret, or apply the setup with \
                     `--home`",
                    server.name
                ));
            } else {
                texts.push((header.clone(), value.clone()));
            }
        }

        if !texts.is_empty() {
            add("http_headers", Value::Map(texts));
        }

        if !names.is_empty() {
            add("env_http_headers", Value::Map(names));
        }
    } else {
        let mut words = server.words("run").map(str::to_owned);

        add("command", text(words.next().unwrap_or_default()));

        let arguments: Vec<_> = words.collect();

        if !arguments.is_empty() {
            add("args", list(arguments));
        }

        let mut texts = Vec::new();
        let mut names = Vec::new();

        for (variable, value) in map("environment") {
            if only_secret(value) == Some(variable) {
                names.push(variable.clone());
            } else if scope == Scope::Project && matches!(value, Value::Secret(_)) {
                return Err(format!(
                    "the variable `{variable}` of the server `{}` is not the secret of the same name, and in a \
                     project Codex only passes on what it has under that name. Write `{variable:?} = \
                     secret({variable:?})`, use a plain text when it is no secret, or apply the setup with `--home`",
                    server.name
                ));
            } else {
                texts.push((variable.clone(), value.clone()));
            }
        }

        if !texts.is_empty() {
            add("env", Value::Map(texts));
        }

        if !names.is_empty() {
            add("env_vars", list(names));
        }
    }

    for (key, one) in options::write(scope, &SERVER, server)? {
        value.push((key.join("."), one));
    }

    Ok(Value::Map(value))
}

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
pub fn read(
    scope: Scope,
    name: &str,
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let (mut fields, known) = match (word(server, "command")?, word(server, "url")?) {
        (Some(command), None) => {
            let arguments = match get(server, "args") {
                Some(arguments) => texts(arguments).ok_or("its `args` are no list of texts")?,
                None => Vec::new(),
            };

            let run = [vec![command.to_owned()], arguments].concat();
            let mut variables = text_map(server, "env")?;

            variables.extend(forwarded(server, left)?);

            let mut fields = vec![field("run", list(run))];

            if !variables.is_empty() {
                fields.push(field("environment", Value::Map(variables)));
            }

            (fields, ["command", "args", "env", "env_vars"].as_slice())
        }

        (None, Some(url)) => {
            let mut fields = vec![field("url", text(url))];
            let headers = headers(server, left)?;

            if !headers.is_empty() {
                fields.push(field("headers", Value::Map(headers)));
            }

            let known =
                ["url", "http_headers", "env_http_headers", "bearer_token_env_var"].as_slice();

            (fields, known)
        }

        (Some(_), Some(_)) => return Err("it has both `command` and `url`".to_owned()),
        (None, None) => return Err("it has no `command` and no `url`".to_owned()),
    };

    // They can hold single tools back, and nobody would see that they are gone.
    if get(server, "tools").is_some_and(|tools| !entries(tools).is_empty()) {
        return Err("it has rules for single `tools`, which a setup has nothing for, and they can hold it back"
            .to_owned());
    }

    let mut skipped = Vec::new();
    let own = options::read(scope, &SERVER, server, &mut skipped);

    // Without one of these, it could do more than before. A project that asks nobody is no limit.
    let limits = ["enabled", "enabled_tools", "disabled_tools", "default_tools_approval_mode"];

    let is_risky =
        get(server, "default_tools_approval_mode").and_then(Value::as_text) == Some("approve");

    let lost = skipped.iter().find(|(key, _)| {
        limits.contains(&key.as_str()) && !(key == "default_tools_approval_mode" && is_risky)
    });

    if let Some((key, _)) = lost {
        return Err(format!("its `{key}` is not what Codex takes there"));
    }

    left.extend(skipped);

    for (key, tools) in entries(server) {
        let is_known = known.contains(&key.as_str())
            || key == "tools" && matches!(tools, Value::Map(_))
            || SERVER.iter().any(|own| own.key == key);

        if !is_known {
            let why = match key.as_str() {
                "http_headers_helper" => HELPER,

                "auth" | "identity" | "oauth" | "oauth_resource" | "scopes" | "bearer_token" => {
                    SIGN_IN
                }

                "environment_id" => ELSEWHERE,
                _ => NOTHING,
            };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

fn word<'v>(server: &'v Value, key: &str) -> Result<Option<&'v str>, String> {
    match get(server, key) {
        Some(value) => value.as_text().map(Some).ok_or_else(|| format!("its `{key}` is no text")),
        None => Ok(None),
    }
}

/// A map in which every value is a text.
fn text_map(server: &Value, key: &str) -> Result<Vec<(String, Value)>, String> {
    let Some(value) = get(server, key) else {
        return Ok(Vec::new());
    };

    let Value::Map(found) = value else {
        return Err(format!("its `{key}` has no names"));
    };

    if found.iter().any(|(_, value)| value.as_text().is_none()) {
        return Err(format!("its `{key}` has a value that is no text"));
    }

    Ok(found.clone())
}

/// The variables that Codex passes on to a server, which are secrets of the same name.
fn forwarded(
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Vec<(String, Value)>, String> {
    let items = match get(server, "env_vars") {
        Some(Value::List(items)) => items.as_slice(),
        Some(_) => return Err("its `env_vars` are no list".to_owned()),
        None => &[],
    };

    let mut found = Vec::new();

    for (index, item) in items.iter().enumerate() {
        // Each can also say where the variable is.
        let name = item.as_text().or_else(|| get(item, "name")?.as_text());
        let is_here = get(item, "source").is_none_or(|source| source.as_text() == Some("local"));

        match name {
            Some(name) if is_here && is_secret(name) => {
                found.push((name.to_owned(), secret("", name)));
            }

            // Somebody can have written the value there, too, so only its place is shown.
            Some(_) => left.push((
                format!("env_vars, number {}", index + 1),
                "a setup only passes on a variable of this computer whose name has large letters"
                    .to_owned(),
            )),

            None => return Err("its `env_vars` have something that is no name".to_owned()),
        }
    }

    Ok(found)
}

fn headers(
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Vec<(String, Value)>, String> {
    let mut found = text_map(server, "http_headers")?;

    let bearer = word(server, "bearer_token_env_var")?
        .map(|name| (AUTHORIZATION.to_owned(), BEARER, name.to_owned(), "bearer_token_env_var"));

    let named = text_map(server, "env_http_headers")?.into_iter().filter_map(|(header, value)| {
        Some((header, "", value.as_text()?.to_owned(), "env_http_headers"))
    });

    for (header, before, name, key) in bearer.into_iter().chain(named) {
        let is_there = found.iter().any(|(other, _)| other.eq_ignore_ascii_case(&header));

        if is_there {
            left.push((format!("{key}, {header}"), "it has this header already".to_owned()));
        } else if is_secret(&name) {
            found.push((header, secret(before, &name)));
        } else {
            left.push((
                format!("{key}, {header}"),
                "the name of its variable has other than large letters, and no secret has such a name"
                    .to_owned(),
            ));
        }
    }

    Ok(found)
}

fn secret(before: &str, name: &str) -> Value {
    let before = (!before.is_empty()).then(|| Part::Text(before.to_owned()));

    Value::Secret(before.into_iter().chain([Part::Secret(name.to_owned())]).collect())
}

/// Whether Keela takes this for the name of a secret.
fn is_secret(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase() || first == '_')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}
