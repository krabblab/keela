//! How Codex gets work from a program, and what its answer means.
//!
//! See <https://learn.chatgpt.com/docs/non-interactive-mode> and <https://learn.chatgpt.com/docs/permissions>.

use std::collections::BTreeMap;

use keela_target::{Argument, Asks, Block, Call, Feature, Given, Outcome, Reply, Task, Value};
use serde_json::json;

use crate::describe::NAME;

/// What counts for an agent that is asked.
///
/// Its only tool is a shell in a sandbox, so it can be held to paths and hosts, and not to tools or commands. It counts
/// tokens and no money.
const FEATURES: [(&str, &[&str]); 3] = [
    ("agent", &["instructions", "model"]),
    ("agent.allow", &["read", "write", "connect"]),
    ("agent.deny", &["read", "connect"]),
];

const EFFORT: &str = "model_reasoning_effort";

/// Its login, and where that is: <https://learn.chatgpt.com/docs/config-file/environment-variables>.
const VARIABLES: [&str; 5] = [
    "CODEX_API_KEY",
    "CODEX_ACCESS_TOKEN",
    "CODEX_HOME",
    "CODEX_CA_CERTIFICATE",
    "OPENAI_IDENTITY_TOKEN_FILE",
];

/// What every run has. The settings and rules of the person could allow more than anybody agreed to. An older Codex does
/// not know the permissions below, and has to fail instead of working without them.
const ALWAYS: [&str; 7] = [
    "exec",
    "--strict-config",
    "--ignore-user-config",
    "--ignore-rules",
    "--ephemeral",
    "--skip-git-repo-check",
    "--color=never",
];

/// Nobody is there to answer. The next ones work outside of the sandbox, and the last one keeps keys away from commands.
const SETTINGS: [(&str, &str); 6] = [
    ("approval_policy", "\"never\""),
    ("web_search", "\"disabled\""),
    ("features.apps", "false"),
    ("features.hooks", "false"),
    ("features.plugins", "false"),
    ("shell_environment_policy.ignore_default_excludes", "false"),
];

/// Folders whose files run something later, or say what an agent may do. The profile for work of Codex keeps them, too.
const KEPT: [&str; 4] = [".agents", ".aws", ".codex", ".git"];

const INSIDE: &str = ":workspace_roots";

pub fn asks() -> Asks {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(|field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: None,
        })
    });

    Asks {
        program: "codex".to_owned(),
        features: features.collect(),
        options: vec![EFFORT.to_owned()],
        limits: Vec::new(),
        only_reads: true,
        stays_inside: true,
        variables: VARIABLES.map(str::to_owned).into(),
    }
}

pub fn ask(task: &Task) -> Result<Call, String> {
    let Task { agent, prompt, schema } = task;

    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    let mut call = Call::default();
    let mut settings = SETTINGS.map(|(key, value)| (key, value.to_owned())).to_vec();

    settings.push(("default_permissions", quoted("keela")));
    settings.push(("permissions.keela", profile(agent)?));

    // Without its proxy, it would reach every host.
    if words(agent, "allow", "connect").next().is_some() {
        settings.push(("features.network_proxy", "true".to_owned()));
    }

    if let Some(effort) = keela_target::values::option(agent, NAME, EFFORT).and_then(Value::as_text)
    {
        settings.push((EFFORT, quoted(effort)));
    }

    call.arguments.extend(ALWAYS.map(text));

    for (key, value) in settings {
        call.arguments.extend([text("--config"), text(&format!("{key}={value}"))]);
    }

    if let Some(model) = word("model") {
        if model.starts_with('-') {
            return Err(format!(
                "`--model` of Codex cannot take {model:?}, because what begins with `-` is another option there"
            ));
        }

        call.arguments.extend([text("--model"), text(model)]);
    }

    // Everybody on the computer can see the arguments, and no other place for instructions adds to those of Codex.
    let mut input: Vec<_> = word("instructions").into_iter().chain([prompt.as_str()]).collect();
    let schema = schema.as_ref().map(|schema| (is_strict(schema), schema.to_string()));
    let asked;

    match schema {
        Some((true, schema)) => {
            call.arguments
                .extend([text("--output-schema"), Argument::File("schema.json".to_owned())]);

            call.files.push(Given { name: "schema.json".to_owned(), text: schema });
        }

        Some((false, schema)) => {
            asked = format!(
                "Answer with one JSON value and nothing else. It has to fit this JSON Schema:\n{schema}"
            );

            input.push(&asked);
        }

        None => {}
    }

    call.input = input.join("\n\n");
    call.arguments.push(text("-"));

    Ok(call)
}

/// Whether the service takes a schema: it wants an object in which every field is needed and no other can be there. See
/// <https://platform.openai.com/docs/guides/structured-outputs#supported-schemas>.
fn is_strict(schema: &serde_json::Value) -> bool {
    schema["type"] == "object" && has_only_needed_fields(schema)
}

fn has_only_needed_fields(schema: &serde_json::Value) -> bool {
    let all = |key: &str| {
        let inner = schema[key].as_object();

        inner.is_none_or(|inner| inner.values().all(has_only_needed_fields))
    };

    let is_object = schema["type"] == "object";
    let needed = schema["required"].as_array().map_or(0, Vec::len);
    let fields = schema["properties"].as_object().map_or(0, serde_json::Map::len);

    schema.as_object().is_some_and(|schema| !schema.is_empty())
        && (!is_object || schema["additionalProperties"] == false && needed == fields)
        && all("properties")
        && all("$defs")
        && schema.get("items").is_none_or(has_only_needed_fields)
        && schema["anyOf"].as_array().is_none_or(|any| any.iter().all(has_only_needed_fields))
}

/// What commands reach. They read what every tool needs, and the folder of the work.
///
/// For Codex the closest path counts, also below one that is denied. So what a limit covers is left out here.
fn profile(agent: &Block) -> Result<String, String> {
    let all = |kind: &'static str, field: &'static str| {
        words(agent, kind, field)
            .map(move |path| Place::new(kind, path))
            .collect::<Result<Vec<_>, _>>()
    };

    let denied = all("deny", "read")?;
    let written = all("allow", "write")?;
    let mut read = all("allow", "read")?;

    read.retain(|place| !written.iter().any(|written| written.covers(place)));

    let mut folders = BTreeMap::from([
        (":minimal", BTreeMap::from([(".".to_owned(), "read")])),
        (INSIDE, BTreeMap::from([(".".to_owned(), "read")])),
    ]);

    for (places, access) in [(read, "read"), (written, "write")] {
        for place in places {
            if !denied.iter().any(|denied| denied.denies(&place)) {
                folders.entry(place.folder).or_default().insert(place.inside(), access);
            }
        }
    }

    for access in folders.values_mut() {
        let written = access.iter().filter(|(_, access)| **access == "write");
        let written: Vec<_> = written.map(|(path, _)| path.clone()).collect();

        for path in written {
            for kept in KEPT {
                // The closer path would open again what a name alone closes in every folder.
                let is_closed =
                    denied.iter().any(|place| place.is_everywhere() && fits(place.names[0], kept));

                let kept = if path == "." { kept.to_owned() } else { format!("{path}/{kept}") };

                let least = if is_closed { "deny" } else { "read" };

                access.entry(kept).or_insert(least);
            }
        }
    }

    for place in &denied {
        if !place.is_everywhere() {
            folders.entry(place.folder).or_default().insert(place.inside(), "deny");
            continue;
        }

        // Codex looks for files with a pattern, so a folder needs one for what is in it.
        let name = place.inside();

        for (_, access) in folders.iter_mut().filter(|(folder, _)| **folder != ":minimal") {
            for pattern in [name.clone(), format!("**/{name}"), format!("**/{name}/**")] {
                access.insert(pattern, "deny");
            }
        }
    }

    let hosts = ["allow", "deny"]
        .into_iter()
        .flat_map(|kind| words(agent, kind, "connect").map(move |host| (host, kind)))
        .collect::<BTreeMap<_, _>>();

    if let Some(host) = hosts.keys().find(|host| host.contains([':', '/']) || host.is_empty()) {
        return Err(format!(
            "`connect` of an agent that is asked cannot have {host:?}: Codex takes only the name of a host, for every port of it"
        ));
    }

    let is_open = words(agent, "allow", "connect").next().is_some();

    Ok(toml(&json!({
        "filesystem": folders,
        "network": { "enabled": is_open, "domains": hosts },
    })))
}

/// A path as Codex has it: in the folder of the work, or a whole one.
struct Place<'p> {
    folder: &'p str,
    names: Vec<&'p str>,
}

impl<'p> Place<'p> {
    fn new(kind: &str, path: &'p str) -> Result<Self, String> {
        let is_drive = path.as_bytes().get(1) == Some(&b':');
        let is_whole = is_drive || path.starts_with(['/', '\\', '~']);
        let plain = path.strip_suffix("/**").filter(|_| kind == "deny").unwrap_or(path);

        let names: Vec<_> =
            plain.split(['/', '\\']).filter(|name| !matches!(*name, "" | ".")).collect();

        let is_pattern = plain.contains(['*', '?', '[', '{']);

        let why = if path.trim() != path || path.is_empty() || path.contains(char::is_control) {
            "it has to be one line without spaces around it"
        } else if names.contains(&"..") {
            "it cannot leave a folder with `..`. Write the whole path, or begin it with `~/`"
        } else if path.starts_with([':', '!']) || path.starts_with('~') && !path.starts_with("~/") {
            "it means something else there"
        } else if is_pattern && (kind == "allow" || is_whole || names.len() > 1) {
            "it takes a pattern only in `deny`, for one name, as in `*.env`"
        } else {
            let folder = if is_whole { plain } else { INSIDE };

            return Ok(Self { folder, names });
        };

        Err(format!("`{kind}` of an agent that is asked cannot have {path:?}: {why}"))
    }

    fn is_inside(&self) -> bool {
        self.folder == INSIDE
    }

    /// Whether it is a name alone, which a limit has in every folder.
    fn is_everywhere(&self) -> bool {
        self.is_inside() && self.names.len() == 1
    }

    /// The way from its folder.
    fn inside(&self) -> String {
        if self.is_inside() && !self.names.is_empty() {
            self.names.join("/")
        } else {
            ".".to_owned()
        }
    }

    /// Whether another place is in this one.
    fn covers(&self, other: &Self) -> bool {
        self.is_inside() == other.is_inside() && other.names.starts_with(&self.names)
    }

    /// The same for a limit.
    fn denies(&self, other: &Self) -> bool {
        self.covers(other)
            || self.is_everywhere() && other.names.iter().any(|name| fits(self.names[0], name))
    }
}

/// Whether a name fits a pattern with `*`. Of other signs, each fits, because this only finds what is too much.
fn fits(pattern: &str, name: &str) -> bool {
    let parts: Vec<_> = pattern.split(['*', '?', '[', ']', '{', '}', ',']).collect();

    if let [whole] = parts.as_slice() {
        return *whole == name;
    }

    let mut rest = name;

    name.starts_with(parts[0])
        && parts.iter().all(|part| match rest.split_once(part) {
            Some((_, after)) => {
                rest = after;
                true
            }

            None => false,
        })
}

fn words<'a>(agent: &'a Block, kind: &str, field: &'a str) -> impl Iterator<Item = &'a str> {
    let permission = agent.field(kind).and_then(|field| field.value.as_block());

    permission.into_iter().flat_map(move |permission| permission.words(field))
}

/// A value for `--config`, which takes TOML on one line. A key with a dot stands inside of it, because Codex takes the
/// one before `=` apart.
fn toml(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(fields) => {
            let fields: Vec<_> = fields
                .iter()
                .map(|(key, value)| format!("{} = {}", quoted(key), toml(value)))
                .collect();

            format!("{{ {} }}", fields.join(", "))
        }

        serde_json::Value::String(text) => quoted(text),
        other => other.to_string(),
    }
}

/// JSON writes a text on one line as TOML does.
fn quoted(text: &str) -> String {
    json!(text).to_string()
}

fn text(text: &str) -> Argument {
    Argument::Text(text.to_owned())
}

/// Codex writes the answer alone, and everything else as an error.
pub fn answer(outcome: &Outcome) -> Result<Reply, String> {
    let Outcome { status, output, errors, has_schema } = outcome;

    if *status != 0 {
        let lines = || errors.lines().map(str::trim).filter(|line| !line.is_empty());
        let said = lines().rfind(|line| line.to_ascii_lowercase().starts_with("error"));

        return Err(said
            .or_else(|| lines().next_back())
            .map_or_else(|| format!("it ended with {status} and gave no reason"), str::to_owned));
    }

    let text = output.strip_suffix('\n').unwrap_or(output);

    if text.trim().is_empty() {
        return Err("it ended without an answer".to_owned());
    }

    if !has_schema {
        return Ok(Reply { text: text.to_owned() });
    }

    let answer = without_fence(text);

    // It stays as it is, because reading a number can round it.
    serde_json::from_str::<serde_json::Value>(answer)
        .map(|_| Reply { text: answer.to_owned() })
        .map_err(|_| "it answered with something that is no JSON value".to_owned())
}

/// JSON that stands in a block of code, as models like to write it.
fn without_fence(text: &str) -> &str {
    let inner = text.trim().strip_prefix("```").and_then(|text| text.strip_suffix("```"));

    inner.map_or(text, |inner| inner.strip_prefix("json").unwrap_or(inner).trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(fields: &serde_json::Value, schema: Option<serde_json::Value>) -> Task {
        let agent = json!({ "kind": "agent", "name": "fixer", "fields": fields });

        serde_json::from_value(json!({ "agent": agent, "prompt": "Look at it", "schema": schema }))
            .unwrap()
    }

    fn block(kind: &str, fields: &[(&str, &[&str])]) -> serde_json::Value {
        let field = |(name, words): &(&str, &[&str])| {
            let words: Vec<_> = words.iter().map(|word| json!({ "text": word })).collect();

            json!({ "name": name, "value": { "list": words } })
        };

        let fields: Vec<_> = fields.iter().map(field).collect();

        json!({
            "name": kind,
            "value": { "block": { "kind": kind, "name": "", "fields": fields } }
        })
    }

    fn arguments(call: &Call) -> Vec<String> {
        let shown = call.arguments.iter().map(|argument| match argument {
            Argument::Text(text) | Argument::Schema(text) => text.clone(),
            Argument::File(name) => format!("@{name}"),
        });

        shown.collect()
    }

    fn files(fields: &serde_json::Value) -> String {
        let call = ask(&task(fields, None)).unwrap();

        let found = arguments(&call).into_iter().find_map(|text| {
            let (_, files) = text.strip_prefix("permissions.keela=")?.split_once("\":workspace")?;

            Some(files.to_owned())
        });

        found.unwrap()
    }

    #[test]
    fn an_agent_only_reads_until_it_may_do_more() {
        let call = ask(&task(&json!([]), None)).unwrap();

        assert_eq!(call.input, "Look at it");
        assert!(call.files.is_empty());

        assert_eq!(
            arguments(&call),
            [
                "exec",
                "--strict-config",
                "--ignore-user-config",
                "--ignore-rules",
                "--ephemeral",
                "--skip-git-repo-check",
                "--color=never",
                "--config",
                r#"approval_policy="never""#,
                "--config",
                r#"web_search="disabled""#,
                "--config",
                "features.apps=false",
                "--config",
                "features.hooks=false",
                "--config",
                "features.plugins=false",
                "--config",
                "shell_environment_policy.ignore_default_excludes=false",
                "--config",
                r#"default_permissions="keela""#,
                "--config",
                r#"permissions.keela={ "filesystem" = { ":minimal" = { "." = "read" }, ":workspace_roots" = { "." = "read" } }, "network" = { "domains" = {  }, "enabled" = false } }"#,
                "-",
            ]
        );

        let profile = profile(&task(&json!([]), None).agent).unwrap();

        assert!(keela_target::toml::read(&format!("profile = {profile}"), "Codex").is_ok());
    }

    #[test]
    fn everything_reaches_a_control_of_its_own() {
        let own = json!({
            "name": "codex",
            "value": { "block": { "kind": "codex", "name": "", "fields": [
                { "name": "model_reasoning_effort", "value": { "text": "low" } },
            ] } }
        });

        let fields = json!([
            { "name": "instructions", "value": { "text": "Fix it." } },
            { "name": "model", "value": { "text": "gpt-5" } },
            block("allow", &[("connect", &["example.com"])]),
            block("deny", &[("connect", &["ads.example.com"])]),
            own,
        ]);

        let call = ask(&task(&fields, None)).unwrap();
        let arguments = arguments(&call);

        assert_eq!(call.input, "Fix it.\n\nLook at it");

        for wanted in ["features.network_proxy=true", r#"model_reasoning_effort="low""#, "gpt-5"] {
            assert!(arguments.iter().any(|text| text == wanted), "{wanted}");
        }

        let hosts = r#""network" = { "domains" = { "ads.example.com" = "deny", "example.com" = "allow" }, "enabled" = true }"#;

        assert!(arguments.iter().any(|text| text.contains(hosts)), "{arguments:?}");
    }

    #[test]
    fn a_limit_counts_below_and_above_what_is_allowed() {
        let written = json!([block("allow", &[("write", &["."]), ("read", &["docs"])])]);

        assert!(
            files(&written).starts_with(
                r#"_roots" = { "." = "write", ".agents" = "read", ".aws" = "read", ".codex" = "read", ".git" = "read" } }"#
            ),
            "{}",
            files(&written)
        );

        let limited = json!([
            block("allow", &[("write", &["src", "keys/a", "deep/keys/b", "/srv/x", "x/a.pem"])]),
            block("deny", &[("read", &["keys", "*.pem", "/srv", "a/b"])]),
        ]);

        let below = json!([
            block("allow", &[("write", &["sub", "own/.git"])]),
            block("deny", &[("read", &[".aws"])]),
        ]);

        let shown = files(&below);

        for wanted in [
            r#""sub" = "write""#,
            r#""sub/.git" = "read""#,
            r#""sub/.codex" = "read""#,
            r#""sub/.agents" = "read""#,
            r#""sub/.aws" = "deny""#,
            r#""own/.git" = "write""#,
        ] {
            assert!(shown.contains(wanted), "{wanted}: {shown}");
        }

        let files = files(&limited);

        assert!(files.contains(r#""src" = "write""#), "{files}");
        assert!(files.contains(r#""a/b" = "deny""#), "{files}");
        assert!(files.contains(r#""**/keys/**" = "deny""#), "{files}");
        assert_eq!(files.matches(r#"= "write""#).count(), 1, "{files}");
    }

    #[test]
    fn a_name_is_held_back_in_other_folders_too() {
        let fields = json!([
            block("allow", &[("read", &["/srv/more"])]),
            block("deny", &[("read", &[".env"])]),
        ]);

        let call = ask(&task(&fields, None)).unwrap();

        let elsewhere = r#""/srv/more" = { "**/.env" = "deny", "**/.env/**" = "deny", "." = "read", ".env" = "deny" }"#;

        assert!(arguments(&call).iter().any(|text| text.contains(elsewhere)));
    }

    #[test]
    fn a_model_begins_no_other_option() {
        let model = json!([{ "name": "model", "value": { "text": "--add-dir=/" } }]);

        assert_eq!(
            ask(&task(&model, None)).unwrap_err(),
            "`--model` of Codex cannot take \"--add-dir=/\", because what begins with `-` is another option there"
        );
    }

    #[test]
    fn what_would_mean_something_else_is_refused() {
        for (kind, field, word, wanted) in [
            (
                "allow",
                "read",
                "../more",
                "`allow` of an agent that is asked cannot have \"../more\": it cannot leave a folder with `..`. Write the whole path, \
                 or begin it with `~/`",
            ),
            (
                "allow",
                "write",
                ":root",
                "`allow` of an agent that is asked cannot have \":root\": it means something else there",
            ),
            (
                "allow",
                "read",
                "/srv/*",
                "`allow` of an agent that is asked cannot have \"/srv/*\": it takes a pattern only in `deny`, for one name, as in \
                 `*.env`",
            ),
            (
                "deny",
                "read",
                " a",
                "`deny` of an agent that is asked cannot have \" a\": it has to be one line without spaces around it",
            ),
            (
                "allow",
                "connect",
                "example.com:8080",
                "`connect` of an agent that is asked cannot have \"example.com:8080\": Codex takes only the name of a host, for \
                 every port of it",
            ),
        ] {
            let fields = json!([block(kind, &[(field, &[word])])]);

            assert_eq!(ask(&task(&fields, None)).unwrap_err(), wanted);
        }
    }

    /// The service refuses a schema with a field that can be left out.
    #[test]
    fn a_schema_that_codex_cannot_take_stands_in_the_input() {
        let schema = |required: &[&str]| {
            json!({
                "type": "object",
                "properties": { "a": { "type": "string" }, "b": { "type": "integer" } },
                "required": required,
                "additionalProperties": false
            })
        };

        let strict = ask(&task(&json!([]), Some(schema(&["a", "b"])))).unwrap();

        assert_eq!(strict.input, "Look at it");
        assert_eq!(strict.files[0].text, schema(&["a", "b"]).to_string());

        assert!(
            arguments(&strict)
                .ends_with(&["--output-schema", "@schema.json", "-"].map(str::to_owned))
        );

        for other in [
            schema(&["a"]),
            json!({ "type": "string" }),
            json!({ "type": "object", "additionalProperties": { "type": "string" } }),
            json!({
                "type": "object",
                "properties": { "a": { "type": "array", "items": schema(&[]) } },
                "required": ["a"],
                "additionalProperties": false
            }),
        ] {
            let call = ask(&task(&json!([]), Some(other.clone()))).unwrap();

            assert!(call.files.is_empty());
            assert!(call.input.ends_with(&format!("this JSON Schema:\n{other}")), "{}", call.input);
        }
    }

    fn reply(status: i32, output: &str, errors: &str, has_schema: bool) -> Result<String, String> {
        let (output, errors) = (output.to_owned(), errors.to_owned());

        answer(&Outcome { status, output, errors, has_schema }).map(|reply| reply.text)
    }

    #[test]
    fn only_a_run_that_went_well_has_an_answer() {
        assert_eq!(reply(0, "Done\n", "thinking", false).unwrap(), "Done");
        assert_eq!(reply(0, "```json\n{\"a\": 1.10}\n```\n", "", true).unwrap(), "{\"a\": 1.10}");
        assert_eq!(reply(0, "```\nls\n```\n", "", false).unwrap(), "```\nls\n```");

        assert_eq!(
            reply(0, "Sure!", "", true).unwrap_err(),
            "it answered with something that is no JSON value"
        );

        for (status, output, errors, wanted) in [
            (0, "\n", "", "it ended without an answer"),
            (1, "Done", "codex\nERROR: no login\ntokens used\n12\n", "ERROR: no login"),
            (
                2,
                "",
                "unexpected argument '--strict-config'\n",
                "unexpected argument '--strict-config'",
            ),
            (1, "", "", "it ended with 1 and gave no reason"),
        ] {
            assert_eq!(reply(status, output, errors, false).unwrap_err(), wanted);
        }
    }
}
