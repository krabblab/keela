//! How Claude Code gets work from a program, and what its answer means.
//!
//! See <https://code.claude.com/docs/en/headless> and <https://code.claude.com/docs/en/cli-reference>.

use keela_target::{
    Argument, Asks, Block, Call, Feature, Given, Outcome, Reply, Scope, Task, Value,
};

use serde_json::json;
use serde_json::value::RawValue;

use crate::rules::{self, is_whole};
use crate::tools;
use crate::values::{option, option_texts};

/// What counts for an agent that is asked. It has more than a subagent, because the whole run is for it.
const FEATURES: [(&str, &[&str]); 3] = [
    ("agent", &["instructions", "model", "tools", "budget"]),
    ("agent.allow", &["read", "write", "run", "connect"]),
    ("agent.deny", &["read", "write", "run", "connect"]),
];

const OPTIONS: [&str; 3] = ["disallowed_tools", "max_turns", "effort"];

/// All options that take something away. Those that are not above are only for a subagent.
const LIMITS: [&str; 5] =
    ["disallowed_tools", "max_turns", "other_tools", "permission_mode", "isolation"];

/// Its login, and where that is: <https://code.claude.com/docs/en/env-vars>.
const VARIABLES: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CONFIG_DIR",
];

/// What every run has.
///
/// `--restricted` leaves out the settings of the project and of the person, with their rules and hooks, and keeps the
/// tools for files in the folder. `dontAsk` refuses whatever a person would have to allow. Servers and skills can do
/// more than anybody agreed to, and a prompt that begins with `/` would start one.
const ALWAYS: [&str; 10] = [
    "--print",
    "--output-format",
    "json",
    "--restricted",
    "--permission-mode",
    "dontAsk",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--no-chrome",
    "--no-session-persistence",
];

const TOOLS_TO_READ: [&str; 2] = ["read", "search"];

pub fn asks() -> Asks {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(|field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: None,
        })
    });

    Asks {
        program: "claude".to_owned(),
        features: features.collect(),
        options: OPTIONS.map(str::to_owned).into(),
        limits: LIMITS.map(str::to_owned).into(),
        only_reads: true,
        stays_inside: true,
        variables: VARIABLES.map(str::to_owned).into(),
    }
}

pub fn ask(task: &Task) -> Result<Call, String> {
    let Task { agent, prompt, schema } = task;

    let mut call = Call { input: prompt.clone(), ..Call::default() };
    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    call.arguments.extend(ALWAYS.map(text));

    flag(&mut call, "--tools", [tools_of(agent).join(",")]);

    for (kind, name, more) in [
        ("allow", "--allowedTools", Vec::new()),
        ("deny", "--disallowedTools", option_texts(agent, "disallowed_tools")),
    ] {
        let rules = rules_of(agent, kind)?.into_iter().chain(more).collect::<Vec<_>>();

        // A flag without a value would take the next one.
        if !rules.is_empty() {
            flag(&mut call, name, rules);
        }
    }

    if let Some(model) = word("model") {
        flag(&mut call, "--model", [model.to_owned()]);
    }

    if let Some(Value::Usd(most)) = agent.field("budget").map(|field| &field.value) {
        flag(&mut call, "--max-budget-usd", [most.clone()]);
    }

    if let Some(Value::Int(most)) = option(agent, "max_turns") {
        flag(&mut call, "--max-turns", [most.to_string()]);
    }

    if let Some(effort) = option(agent, "effort").and_then(Value::as_text) {
        flag(&mut call, "--effort", [effort.to_owned()]);
    }

    // Everybody on the computer can see the arguments.
    if let Some(instructions) = word("instructions") {
        file(&mut call, "--append-system-prompt-file", "instructions.md", instructions.to_owned());
    }

    file(&mut call, "--settings", "settings.json", settings(agent));

    if let Some(schema) = schema {
        call.arguments.push(text("--json-schema"));
        call.arguments.push(Argument::Schema(schema.to_string()));
    }

    Ok(call)
}

/// The tools it has at all. Without a list, those that its permissions are for.
fn tools_of(agent: &Block) -> Vec<String> {
    if agent.field("tools").is_some() {
        return tools::names(agent.words("tools"));
    }

    let needed = [("write", "edit"), ("run", "run"), ("connect", "fetch")]
        .into_iter()
        .filter(|(field, _)| allowed(agent, field).next().is_some())
        .map(|(_, tool)| tool);

    tools::names(TOOLS_TO_READ.into_iter().chain(needed))
}

fn allowed<'a>(agent: &'a Block, field: &'a str) -> impl Iterator<Item = &'a str> {
    let allow = agent.field("allow").and_then(|field| field.value.as_block());

    allow.into_iter().flat_map(move |block| block.words(field))
}

fn rules_of(agent: &Block, kind: &str) -> Result<Vec<String>, String> {
    let Some(permission) = agent.field(kind).and_then(|field| field.value.as_block()) else {
        return Ok(Vec::new());
    };

    let mut paths = permission.words("read").chain(permission.words("write"));

    // A folder of the settings and a rule do not begin in the same place then.
    if kind == "allow"
        && paths
            .any(|path| path.starts_with('~') || path.split(['/', '\\']).any(|name| name == ".."))
    {
        return Err(
            "the `allow` of an agent that is asked cannot have a path with `~` or `..`. Write the whole path"
                .to_owned(),
        );
    }

    let mut texts = permission.fields.iter().flat_map(|field| permission.words(&field.name));

    // Out of brackets, a comma would begin another rule that nobody agreed to.
    if texts.any(|text| text.contains(['(', ')'])) {
        return Err(format!(
            "the `{kind}` of an agent that is asked cannot have a bracket, because Claude Code reads it as the end of a rule"
        ));
    }

    // Rules in the arguments begin in the folder of the work, like those of a project.
    rules::write_for(Scope::Project, "agent", &agent.name, permission)
}

/// Settings that no flag has. Notes of earlier sessions are outside of the folder.
fn settings(agent: &Block) -> String {
    let folders: Vec<_> = allowed(agent, "read")
        .chain(allowed(agent, "write"))
        .filter(|path| is_whole(path))
        .collect();

    let settings = json!({
        "autoMemoryEnabled": false,
        "permissions": { "additionalDirectories": folders },
    });

    settings.to_string()
}

fn text(text: &str) -> Argument {
    Argument::Text(text.to_owned())
}

fn flag(call: &mut Call, name: &str, values: impl IntoIterator<Item = String>) {
    call.arguments.push(text(name));
    call.arguments.extend(values.into_iter().map(Argument::Text));
}

fn file(call: &mut Call, flag: &str, name: &str, content: String) {
    call.arguments.push(text(flag));
    call.arguments.push(Argument::File(name.to_owned()));
    call.files.push(Given { name: name.to_owned(), text: content });
}

/// The end of a run: <https://code.claude.com/docs/en/agent-sdk/typescript#sdkresultmessage>. An answer to a schema
/// stays as it is, because reading a number can round it.
#[derive(serde::Deserialize)]
struct Ended {
    subtype: String,
    is_error: bool,
    result: Option<String>,
    #[serde(default)]
    earlier_results: Vec<String>,
    structured_output: Option<Box<RawValue>>,
    #[serde(default)]
    errors: Vec<String>,
}

pub fn answer(outcome: &Outcome) -> Result<Reply, String> {
    let Ok(ended) = serde_json::from_str::<Ended>(&outcome.output) else {
        // It says there what is wrong with its flags or its login.
        let said = outcome.errors.lines().rev().find(|line| !line.trim().is_empty());

        return Err(match said {
            Some(said) if outcome.status != 0 => said.trim().to_owned(),
            _ => format!("it ended with {} and without an answer that can be read", outcome.status),
        });
    };

    let Ended { subtype, is_error, result, earlier_results, structured_output, errors } = ended;

    let why = match &*subtype {
        "success" if !is_error && outcome.status == 0 => None,
        "success" => result.clone(),
        "error_max_turns" => Some("it took as many steps as its `max_turns` allows".to_owned()),
        "error_max_budget_usd" => Some("it reached its `budget`".to_owned()),

        "error_max_structured_output_retries" => {
            Some("it found no answer of the type that was asked for".to_owned())
        }

        _ => Some(errors.join(" ")),
    };

    if let Some(why) = why {
        let has_reason = !why.trim().is_empty();

        return Err(if has_reason { why } else { "it failed and gave no reason".to_owned() });

    }

    let text = if outcome.has_schema {
        structured_output.map(|answer| answer.get().to_owned())
    } else {
        // Work in the background can start another turn, and only the last one is the result.
        result.map(|last| [earlier_results, vec![last]].concat().join("\n\n"))
    };

    text.map(|text| Reply { text }).ok_or_else(|| "it ended without an answer".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(fields: &serde_json::Value, schema: Option<serde_json::Value>) -> Task {
        let agent = json!({ "kind": "agent", "name": "fixer", "fields": fields });

        serde_json::from_value(json!({ "agent": agent, "prompt": "/init now", "schema": schema }))
            .unwrap()
    }

    fn list(words: &[&str]) -> serde_json::Value {
        let words: Vec<_> = words.iter().map(|word| json!({ "text": word })).collect();

        json!({ "list": words })
    }

    fn block(kind: &str, fields: &[(&str, serde_json::Value)]) -> serde_json::Value {
        let fields: Vec<_> =
            fields.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();

        json!({
            "name": kind,
            "value": { "block": { "kind": kind, "name": "", "fields": fields } }
        })
    }

    /// What stands behind `ALWAYS`, with a file as `@NAME`.
    fn arguments(call: &Call) -> Vec<String> {
        let shown = call.arguments.iter().map(|argument| match argument {
            Argument::Text(text) => text.clone(),
            Argument::File(name) => format!("@{name}"),
            Argument::Schema(schema) => format!("schema {schema}"),
        });

        let mut all: Vec<_> = shown.collect();
        let rest = all.split_off(ALWAYS.len());

        assert_eq!(all, ALWAYS);

        rest
    }

    #[test]
    fn an_agent_only_reads_until_it_may_do_more() {
        let call = ask(&task(&json!([]), None)).unwrap();

        assert_eq!(call.input, "/init now");
        assert_eq!(arguments(&call), ["--tools", "Read,Grep,Glob", "--settings", "@settings.json"]);

        assert_eq!(
            call.files[0].text,
            r#"{"autoMemoryEnabled":false,"permissions":{"additionalDirectories":[]}}"#
        );

        let none = ask(&task(&json!([{ "name": "tools", "value": list(&[]) }]), None)).unwrap();

        assert_eq!(arguments(&none)[..2], ["--tools", ""]);
    }

    #[test]
    fn everything_reaches_a_control_of_its_own() {
        let fields = json!([
            { "name": "instructions", "value": { "text": "Fix it." } },
            { "name": "model", "value": { "text": "sonnet" } },
            { "name": "budget", "value": { "usd": "0.50" } },
            block("allow", &[
                ("run", list(&["make test"])),
                ("write", list(&["src", "/srv/out"])),
                ("connect", list(&["example.com"])),
                ("read", list(&["/srv/more", "docs"])),
            ]),
            block("deny", &[("read", list(&[".env"]))]),
            block("claude_code", &[
                ("disallowed_tools", list(&["LSP"])),
                ("max_turns", json!({ "int": 9 })),
                ("effort", json!({ "text": "low" })),
            ]),
        ]);

        let call = ask(&task(&fields, Some(json!({ "type": "object" })))).unwrap();

        assert_eq!(
            arguments(&call),
            [
                "--tools",
                "Read,Grep,Glob,Edit,Write,Bash,WebFetch",
                "--allowedTools",
                "Bash(make test *)",
                "Edit(/src)",
                "Edit(//srv/out)",
                "WebFetch(domain:example.com)",
                "Read(//srv/more)",
                "Read(/docs)",
                "--disallowedTools",
                "Read(.env)",
                "LSP",
                "--model",
                "sonnet",
                "--max-budget-usd",
                "0.50",
                "--max-turns",
                "9",
                "--effort",
                "low",
                "--append-system-prompt-file",
                "@instructions.md",
                "--settings",
                "@settings.json",
                "--json-schema",
                r#"schema {"type":"object"}"#,
            ]
        );

        assert!(
            call.files[1].text.contains(r#"["/srv/more","/srv/out"]"#),
            "{}",
            call.files[1].text
        );
    }

    /// Nobody was shown the second rule as one.
    #[test]
    fn a_permission_cannot_become_two_rules() {
        let fields = json!([block("allow", &[("run", list(&["ls), Bash(rm"]))])]);

        assert_eq!(
            ask(&task(&fields, None)).unwrap_err(),
            "the `allow` of an agent that is asked cannot have a bracket, because Claude Code reads it as the end of a rule"
        );
    }

    #[test]
    fn a_path_that_begins_elsewhere_has_to_be_whole() {
        for path in ["~/notes", "../more"] {
            let fields = json!([block("allow", &[("read", list(&[path]))])]);

            assert_eq!(
                ask(&task(&fields, None)).unwrap_err(),
                "the `allow` of an agent that is asked cannot have a path with `~` or `..`. Write the whole path"
            );
        }
    }

    fn reply(status: i32, output: &str, errors: &str, has_schema: bool) -> Result<String, String> {
        let (output, errors) = (output.to_owned(), errors.to_owned());

        answer(&Outcome { status, output, errors, has_schema }).map(|reply| reply.text)
    }

    #[test]
    fn only_a_run_that_went_well_has_an_answer() {
        let done = r#"{"type":"result","subtype":"success","is_error":false,"result":"Done","structured_output":{"a": 9007199254740993, "b": 0.10}}"#;

        assert_eq!(reply(0, done, "", false).unwrap(), "Done");
        assert_eq!(reply(0, done, "", true).unwrap(), r#"{"a": 9007199254740993, "b": 0.10}"#);

        let twice =
            r#"{"subtype":"success","is_error":false,"earlier_results":["One"],"result":"Two"}"#;

        assert_eq!(reply(0, twice, "", false).unwrap(), "One\n\nTwo");

        for (status, output, errors, has_schema, wanted) in [
            (0, twice, "", true, "it ended without an answer"),
            (1, done, "", false, "Done"),
            (
                1,
                r#"{"subtype":"success","is_error":true,"result":"Please run /login"}"#,
                "",
                false,
                "Please run /login",
            ),
            (
                0,
                r#"{"subtype":"success","is_error":true,"result":""}"#,
                "",
                false,
                "it failed and gave no reason",
            ),
            (
                1,
                r#"{"subtype":"error_max_budget_usd","is_error":true,"errors":[]}"#,
                "",
                false,
                "it reached its `budget`",
            ),
            (
                1,
                r#"{"subtype":"error_max_turns","is_error":true,"errors":[]}"#,
                "",
                false,
                "it took as many steps as its `max_turns` allows",
            ),
            (
                1,
                r#"{"subtype":"error_max_structured_output_retries","is_error":true}"#,
                "",
                true,
                "it found no answer of the type that was asked for",
            ),
            (
                1,
                r#"{"subtype":"error_during_execution","is_error":true,"errors":["No","luck"]}"#,
                "",
                false,
                "No luck",
            ),
            (
                1,
                "",
                "error: unknown option '--restricted'\n\n",
                false,
                "error: unknown option '--restricted'",
            ),
            (0, "hello", "", false, "it ended with 0 and without an answer that can be read"),
        ] {
            assert_eq!(reply(status, output, errors, has_schema).unwrap_err(), wanted, "{output}");
        }
    }
}
