//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Proposal, Scope, Target, hide,
    samples, serve,
};

use serde_json::{Value, json};

use crate::GeminiCli;
use crate::describe::{NAME, description};

fn fixture(name: &str, file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name).join(file);

    std::fs::read_to_string(path).unwrap()
}

fn files(name: &str, scope: Scope) -> Vec<Existing> {
    let place = if scope == Scope::Home { "home" } else { "project" };

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name).join(place);

    gather(&folder, &description(), scope).unwrap().files
}

#[test]
fn every_fixture_gives_its_stored_answers() {
    for (name, scope) in [
        ("team", Scope::Project),
        ("minimal", Scope::Project),
        ("broken", Scope::Project),
        ("person", Scope::Home),
    ] {
        let export = GeminiCli.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = GeminiCli.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for (scope, place) in
        [(Scope::Project, "GEMINI.md"), (Scope::Home, ".gemini/policies/keela.toml")]
    {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = GeminiCli.write(scope, &whole).unwrap().outputs;

        assert!(outputs.iter().any(|output| output.path() == place));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();

    let mut answer = Vec::new();

    serve(&GeminiCli, question.as_slice(), &mut answer).unwrap();

    let answered: Answered = serde_json::from_slice(&answer).unwrap();

    assert_eq!(answered.answer, Answer::Description(description().into()));
}

fn named(kind: &str, name: &str, fields: Value) -> Block {
    serde_json::from_value(json!({ "kind": kind, "name": name, "fields": fields })).unwrap()
}

fn setup(fields: Value) -> Block {
    named("setup", "team", fields)
}

fn text(name: &str, value: &str) -> Value {
    json!({ "name": name, "value": { "text": value } })
}

fn list(name: &str, values: &[&str]) -> Value {
    let values: Vec<_> = values.iter().map(|value| json!({ "text": value })).collect();

    json!({ "name": name, "value": { "list": values } })
}

/// A block without a name inside of another one.
fn inside(kind: &str, fields: Value) -> Value {
    json!({ "name": kind, "value": { "block": { "kind": kind, "name": "", "fields": fields } } })
}

fn own(fields: Value) -> Value {
    inside(NAME, fields)
}

/// A field that lists one block.
fn inner(list: &str, kind: &str, name: &str, fields: Value) -> Value {
    let block = json!({ "block": { "kind": kind, "name": name, "fields": fields } });

    json!({ "name": list, "value": { "list": [block] } })
}

fn refused(scope: Scope, fields: Value) -> String {
    GeminiCli.write(scope, &[setup(fields)]).unwrap_err()
}

/// The one with the highest priority counts, and an answer that somebody gave for good has 950.
#[test]
fn a_limit_counts_more_than_what_is_allowed() {
    let setup = setup(json!([
        inside("deny", json!([list("run", &["rm"])])),
        inside("allow", json!([list("run", &["git", "rm"])])),
        inside("confirm", json!([list("run", &["git push"])])),
        own(json!([
            list("allow_tools", &["mcp_docs_*"]),
            list("deny_tools", &["google_web_search"])
        ])),
    ]));

    let outputs = GeminiCli.write(Scope::Home, &[setup]).unwrap().outputs;
    let shell = "run_shell_command";

    let rule = |tool: &str, command: Option<&str>, decision: &str, priority: i64| {
        let mut entries = vec![json!(["toolName", { "text": tool }])];

        entries.extend(command.map(|command| json!(["commandPrefix", { "text": command }])));
        entries.push(json!(["decision", { "text": decision }]));
        entries.push(json!(["priority", { "int": priority }]));

        json!({ "map": entries })
    };

    let found: Vec<_> = outputs
        .iter()
        .map(|output| match output {
            Output::Item { value, .. } => serde_json::to_value(value).unwrap(),
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(
        found,
        [
            rule(shell, Some("git"), "allow", 300),
            rule(shell, Some("rm"), "allow", 300),
            rule("mcp_docs_*", None, "allow", 300),
            rule(shell, Some("git push"), "ask_user", 970),
            rule(shell, Some("rm"), "deny", 980),
            rule("google_web_search", None, "deny", 980),
        ]
    );
}

#[test]
fn what_gemini_cli_would_not_do_is_refused() {
    let run = || list("run", &["x"]);
    let agent = |name: &str, fields: Value| inner("agents", "agent", name, fields);
    let about = || text("description", "x");

    let variables = |name: &str| json!({ "name": "environment", "value": { "map": [[name, { "text": "x" }]] } });

    for (field, wanted) in [
        (
            inner("mcp", "mcp", "my_docs", json!([run()])),
            "the server `my_docs`: Gemini CLI reads the name of a server up to the first `_`, so a rule for it could \
             miss it. Write `-` instead, as in `mcp \"my-server\"`",
        ),
        (
            inner("mcp", "mcp", "a", json!([text("url", "https://a.example/$KEY")])),
            "the server `a`: a text has `$KEY` in it, and Gemini CLI would put a variable in its place. Take it out",
        ),
        (
            inner("mcp", "mcp", "a", json!([run(), variables("Node_Options")])),
            "the server `a`: Gemini CLI never gives `Node_Options` to a server, because it can make a program run \
             something else. Take it out",
        ),
        (
            text("model", "${MODEL}"),
            "the setup `team`: a text has `${` in it, and Gemini CLI would put a variable in its place. Take it out",
        ),
        (
            own(json!([list("context_files", &["GEMINI.md", "settings.json"])])),
            "the setup `team`: `context_files` cannot have \"settings.json\", because Gemini CLI would send a file with \
             this name to its model, also from `~/.gemini`. Use a name that ends in `.md`, without a folder",
        ),
        (
            text("instructions", "See @.env"),
            "the instructions have `@.env` in them, and Gemini CLI would take in that file, which can be one with \
             keys. Take it out, or put it between backticks if it is only a text",
        ),
        (
            own(json!([text("approval_mode", "default")])),
            "no project can have `approval_mode = \"default\"`, because it would do more there than somebody chose for \
             themselves. Take it out, or apply the setup with `--home`",
        ),
        (
            agent("generalist", json!([about()])),
            "Gemini CLI does not take the agent `generalist`: it has one of its own with this name, and uses that. \
             Give this one another name",
        ),
        (
            agent("clerk", json!([about(), text("instructions", "Never print ${API_KEY}")])),
            "the instructions of the agent `clerk` have `${API_KEY}` in them, and Gemini CLI would look for a value for \
             it and not start the agent. Write it without the `{` and `}`",
        ),
        (
            inside("deny", json!([list("run", &["rm"])])),
            "no project can have `deny`, because Gemini CLI reads no rules of a project. Take it out, or apply the \
             setup with `--home`",
        ),
        (
            own(json!([list("deny_tools", &["glob"])])),
            "no project can have `deny_tools`, because Gemini CLI reads no rules of a project. Take it out, or apply \
             the setup with `--home`",
        ),
        (
            agent("Clerk", json!([about()])),
            "Gemini CLI does not take the agent `Clerk`: its name has a large letter. Write it with small ones",
        ),
        (
            agent("clerk", json!([])),
            "the agent `clerk` needs a `description`, because Gemini CLI refuses an agent without one",
        ),
        (
            agent(
                "clerk",
                json!([about(), own(json!([{ "name": "max_turns", "value": { "int": 0 } }]))]),
            ),
            "the agent `clerk` has 0 for `max_turns`, and Gemini CLI refuses that. Take it out, or write 1 or more",
        ),
        (
            inner("skills", "skill", "node_modules", json!([about()])),
            "Gemini CLI does not look into folders called `node_modules`, so it would never find the skill \
             `node_modules`. Give it another name",
        ),
        (
            inner(
                "hooks",
                "hook",
                "a",
                json!([text("on", "prompt"), text("run", "x"), own(json!([text("matcher", "y")]))]),
            ),
            "the hook `a` has a `matcher`, and Gemini CLI runs it on every `prompt` anyway. Take it out",
        ),
    ] {
        assert_eq!(refused(Scope::Project, json!([field])), wanted);
    }

    for (kind, command) in [("allow", "git *"), ("deny", " rm"), ("deny", "")] {
        let why = refused(Scope::Home, json!([inside(kind, json!([list("run", &[command])]))]));

        assert!(
            why.starts_with(&format!("`run` of `{kind}` in the setup `team` cannot have")),
            "{why}"
        );
    }

    let why = refused(Scope::Home, json!([own(json!([list("deny_tools", &["mcp_my_docs_*"])]))]));

    assert!(
        why.starts_with("`deny_tools` of the setup `team`: \"mcp_my_docs_*\" is no name"),
        "{why}"
    );
}

#[test]
fn instructions_that_nobody_reads_are_refused() {
    let with = |files: &[&str]| {
        setup(json!([text("instructions", "x"), own(json!([list("context_files", files)]))]))
    };

    assert!(GeminiCli.write(Scope::Project, &[with(&["AGENTS.md", "GEMINI.md"])]).is_ok());

    assert_eq!(
        GeminiCli.write(Scope::Project, &[with(&["AGENTS.md"])]).unwrap_err(),
        "the setup `team` has `context_files` without `GEMINI.md`, so Gemini CLI would not read the instructions. Add \
         it to the list"
    );
}

/// With a list of tools, it has only those, and it needs more for a skill and for a server.
#[test]
fn an_agent_with_few_tools_can_use_what_is_its_own() {
    let agent = |fields: Value| {
        let outputs =
            GeminiCli.write(Scope::Project, &[named("agent", "clerk", fields)]).unwrap().outputs;

        match &outputs[0] {
            Output::File { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        }
    };

    let about = || text("description", "x");
    let skill = || inner("skills", "skill", "notes", json!([about()]));

    let server = || inner("mcp", "mcp", "docs", json!([text("url", "https://a.example")]));
    let few = agent(json!([about(), list("tools", &["run"]), skill(), server()]));
    let wanted = "tools:\n  - run_shell_command\n  - activate_skill\n  - mcp_docs_*\n";

    assert!(few.contains(wanted), "{few}");
    assert!(!agent(json!([about(), skill()])).contains("tools:"));
}

fn existing(path: &str, text: &str) -> Existing {
    Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false }
}

/// Nothing would read them, and a setup with both could not be applied.
#[test]
fn instructions_with_another_name_are_no_part_of_a_setup() {
    let settings = r#"{ "context": { "fileName": "AGENTS.md" } }"#;
    let files = [existing("GEMINI.md", "x\n"), existing(".gemini/settings.json", settings)];
    let export = GeminiCli.export(Scope::Project, &files).unwrap();

    assert_eq!(export.left[0].what, "GEMINI.md");
    assert!(GeminiCli.write(Scope::Project, &export.blocks).unwrap().outputs.len() == 1);
}

/// A setup has every limit above what it allows, so a file with another order would mean something else.
#[test]
fn rules_in_another_order_stay_where_they_are() {
    let rule = |decision: &str, priority: u32| {
        format!("[[rule]]\ntoolName = \"glob\"\ndecision = \"{decision}\"\npriority = {priority}\n")
    };

    let files = [
        existing(".gemini/policies/a.toml", &rule("deny", 100)),
        existing(".gemini/policies/b.toml", &rule("allow", 200)),
    ];

    let export = GeminiCli.export(Scope::Home, &files).unwrap();

    assert_eq!(export.blocks, []);
    assert_eq!(export.left.len(), 1);
    assert_eq!(export.left[0].what, ".gemini/policies/, all rules");
}

/// Without the limit, what is allowed would count for more than it did.
#[test]
fn rules_stay_when_a_limit_is_lost() {
    let allow = "[[rule]]\ntoolName = \"glob\"\ndecision = \"allow\"\npriority = 1\n";

    let left = |more: &str| {
        let files = [existing(".gemini/policies/a.toml", &format!("{allow}{more}"))];
        let export = GeminiCli.export(Scope::Home, &files).unwrap();

        assert_eq!(export.blocks, []);

        export
            .left
            .into_iter()
            .map(|left| format!("{}: {}", left.what, left.why))
            .collect::<Vec<_>>()
    };

    let limit =
        "[[rule]]\ntoolName = \"glob\"\nargsPattern = \"key\"\ndecision = \"deny\"\npriority = 9\n";

    assert_eq!(
        left(limit),
        [
            ".gemini/policies/a.toml, `rule`, number 2: it has `argsPattern`, which a setup has nothing for",
            ".gemini/policies/, all rules: a setup cannot have one of the limits, and what is allowed would count \
             without it",
        ]
    );

    // Gemini CLI reads nothing of a file with a rule that it does not take.
    let far = "[[rule]]\ntoolName = \"web_fetch\"\ndecision = \"allow\"\npriority = 1000\n";

    assert_eq!(
        left(far),
        [
            ".gemini/policies/a.toml, `rule`: one of them has a tool, a decision, a priority, or a mode that Gemini CLI does \
             not take, so it reads none of the file"
        ]
    );
}

/// The settings hold back a tool, and nothing in a setup would do it.
#[test]
fn rules_stay_when_the_settings_hold_back_a_tool() {
    let allow = "[[rule]]\ntoolName = \"glob\"\ndecision = \"allow\"\npriority = 1\n";

    let blocks = |settings: &str| {
        let files = [
            existing(".gemini/policies/a.toml", allow),
            existing(".gemini/settings.json", settings),
        ];

        GeminiCli.export(Scope::Home, &files).unwrap().blocks.len()
    };

    assert_eq!(blocks("{}"), 1);
    assert_eq!(blocks(r#"{ "tools": { "exclude": ["web_fetch"] } }"#), 0);
    assert_eq!(blocks(r#"{ "mcp": { "excluded": ["docs"] } }"#), 0);
}

#[test]
fn a_server_that_gemini_cli_reaches_in_another_way_is_named() {
    let left = |server: Value| {
        let settings = json!({ "mcpServers": { "docs": server } }).to_string();
        let files = [existing(".gemini/settings.json", &settings)];
        let export = GeminiCli.export(Scope::Home, &files).unwrap();

        (export.blocks.len(), export.left.len())
    };

    assert_eq!(left(json!({ "type": "http", "url": "https://a.example" })), (1, 0));
    assert_eq!(left(json!({ "url": "https://a.example" })), (1, 1));
    assert_eq!(left(json!({ "command": "x", "httpUrl": "https://a.example" })), (0, 1));
}
