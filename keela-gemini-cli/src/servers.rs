//! MCP servers, in the settings.
//!
//! See <https://geminicli.com/docs/tools/mcp-server>.

use keela_target::options::{self};
use keela_target::values::{block, entries, field, get, list, part, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value};

use crate::describe::NAME;
use crate::options::SERVER;
use crate::variables::{look_at, look_at_expanded, with_secrets, with_variables};

pub const NOTHING: &str = "a setup has nothing for this part of a server";
/// The key for an address, before there was a `type`.
const OLD: &str = "httpUrl";
const SIGN_IN: &str = "it says how Gemini CLI signs in there, and can have a secret";

/// Variables that Gemini CLI never gives to a server, because each can make a program run something else. See
/// <https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/services/environmentSanitization.ts>.
const NEVER_GIVEN: [&str; 31] = [
    "NODE_OPTIONS",
    "NODE_CLI_FLAGS",
    "_FORCE_NODE_OPTIONS",
    "NODE_PATH",
    "ELECTRON_RUN_AS_NODE",
    "PYTHONPATH",
    "PYTHONSTARTUP",
    "RUBYOPT",
    "RUBYLIB",
    "PERL5OPT",
    "PERL5LIB",
    "LD_PRELOAD",
    "LD_AUDIT",
    "LD_DEBUG",
    "LD_PROFILE",
    "LD_LIBRARY_PATH",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_FORCE_FLAT_NAMESPACE",
    "DYLD_LIBRARY_PATH",
    "DYLD_FRAMEWORK_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "DYLD_FALLBACK_FRAMEWORK_PATH",
    "BASH_ENV",
    "ENV",
    "PERL5DB",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "CLASSPATH",
    "DOTNET_STARTUP_HOOKS",
    "CORECLR_PROFILER_PATH",
    "CORECLR_ENABLE_PROFILING",
];

/// The entry of a server.
///
/// People commit the file of a project, and Gemini CLI fills in `${NAME}` there itself. So no secret goes into it, only
/// the name. The settings of a person get the value.
pub fn write(scope: Scope, server: &Block) -> Result<Value, Refused> {
    let Block { name, .. } = server;

    check_name(name).map_err(|why| format!("the server `{name}`: {why}"))?;

    let map = |name: &str| {
        let value = &server.field(name)?.value;

        (!entries(value).is_empty()).then(|| value.clone())
    };

    let mut value = Vec::new();
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    let (more, key) = if let Some(url) = server.field("url") {
        add("type", text("http"));
        add("url", url.value.clone());

        (map("headers"), "headers")
    } else {
        let mut words = server.words("run").map(str::to_owned);

        add("command", text(words.next().unwrap_or_default()));
        add("args", list(words));

        (map("environment"), "env")
    };

    if let Some(more) = more {
        if key == "env" {
            check_variables(&more).map_err(|why| {
                Refused::field("environment", format!("the server `{name}`: {why}"))
            })?;
        }

        look_at_expanded(&more).map_err(|why| {
            Refused::field(
                if key == "env" { "environment" } else { "headers" },
                format!("the server `{name}`: {why}"),
            )
        })?;

        add(key, more);
    }

    for (key, one) in options::write(&SERVER, server)? {
        add(&key.join("."), one);
    }

    let value = Value::Map(value);

    // Before the names of secrets are in there, which only these may have.
    look_at(&value).map_err(|why| format!("the server `{name}`: {why}"))?;

    Ok(match scope {
        Scope::Project => with_variables(&value),
        Scope::Home => value,
    })
}

/// Its policies read the name of a tool as `mcp_SERVER_TOOL`, up to the first `_`. See
/// <https://geminicli.com/docs/reference/policy-engine#special-syntax-for-mcp-tools>.
fn check_name(name: &str) -> Result<(), &'static str> {
    if name.contains('_') {
        return Err(
            "Gemini CLI reads the name of a server up to the first `_`, so a rule for it could miss it. Write `-` \
             instead, as in `mcp \"my-server\"`",
        );
    }

    Ok(())
}

fn check_variables(variables: &Value) -> Result<(), String> {
    let is_never_given = |name: &str| NEVER_GIVEN.iter().any(|one| one.eq_ignore_ascii_case(name));

    match entries(variables).iter().find(|(name, _)| is_never_given(name)) {
        Some((name, _)) => Err(format!(
            "Gemini CLI never gives `{name}` to a server, because it can make a program run something else. Take it out"
        )),

        None => Ok(()),
    }
}

/// Reads one server. What it has beside a block goes to `left`, as its key and the reason.
pub fn read(
    scope: Scope,
    name: &str,
    server: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    check_name(name)?;

    let word = |key: &str| get(server, key).and_then(Value::as_text);

    let is_elsewhere = word("url").or(word(OLD)).is_some();

    if is_elsewhere && word("command").is_some() {
        return Err(
            "it has a `command` and an address, and Gemini CLI only uses the address. Take one out"
                .to_owned(),
        );
    }

    if is_elsewhere && word("type").is_none() && word(OLD).is_none() {
        left.push((
            "url".to_owned(),
            "without a `type`, Gemini CLI also tries the older way `sse`, and a setup only has `http`".to_owned(),
        ));
    }

    let (mut fields, known) = match (word("command"), word("type"), word("url"), word(OLD)) {
        (Some(command), ..) => {
            let arguments = match get(server, "args") {
                Some(arguments) => texts(arguments).ok_or("its `args` are no list of texts")?,
                None => Vec::new(),
            };

            let run = [vec![command.to_owned()], arguments].concat();
            let mut fields = vec![field("run", list(run))];

            if let Some(all) = get(server, "env") {
                check_variables(all)?;
            }

            fields.extend(variables(server, "env", "environment")?);

            (fields, ["command", "args", "env", ""])
        }

        // Gemini CLI takes the old key first when both are there.
        (None, _, _, Some(url)) | (None, None | Some("http"), Some(url), None) => {
            let mut fields = vec![field("url", text(url))];

            fields.extend(variables(server, "headers", "headers")?);

            (fields, ["type", "url", "headers", OLD])
        }

        (None, Some("sse"), ..) => {
            return Err(
                "it is of the type `sse`, and a setup only has `http` for a server elsewhere"
                    .to_owned(),
            );
        }

        _ => return Err("it is no server that Gemini CLI can start or reach".to_owned()),
    };

    fields.iter().try_for_each(|field| {
        if matches!(field.name.as_str(), "environment" | "headers") {
            look_at_expanded(&field.value)
        } else {
            look_at(&field.value)
        }
    })?;

    let mut odd = Vec::new();
    let own = options::read(scope, &SERVER, server, &mut odd);

    // Without its limit, it would have more tools.
    if let Some((key, _)) = odd.iter().find(|(key, _)| key.ends_with("Tools")) {
        return Err(format!("its `{}` is no list of texts", key));
    }

    left.extend(odd);

    for (key, _) in entries(server) {
        let is_read = known.contains(&key.as_str()) || SERVER.iter().any(|own| own.key == key);

        if !is_read {
            let why = match key.as_str() {
                "oauth"
                | "auth"
                | "authProviderType"
                | "targetAudience"
                | "targetServiceAccount" => SIGN_IN,

                "cwd" => "a setup cannot say in which folder a server starts",
                _ => NOTHING,
            };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("mcp", name, fields))
}

fn variables(server: &Value, key: &str, name: &str) -> Result<Option<Field>, String> {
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

    Ok((!found.is_empty()).then(|| field(name, Value::Map(found))))
}
