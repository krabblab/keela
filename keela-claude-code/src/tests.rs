//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Scope, Target, hide, samples,
    serve,
};

use serde_json::json;

use crate::ClaudeCode;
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
        let export = ClaudeCode.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let outputs = ClaudeCode.write(scope, &blocks).unwrap();
        let stored: Vec<Output> = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(outputs, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    let [_, whole] = samples(&description());

    for scope in [Scope::Project, Scope::Home] {
        let outputs = ClaudeCode.write(scope, &whole).unwrap();
        let place = if scope == Scope::Home { ".claude.json" } else { ".mcp.json" };

        assert!(outputs.iter().any(|output| output.path() == place));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();
    let mut answer = Vec::new();

    serve(&ClaudeCode, question.as_slice(), &mut answer).unwrap();

    let answered: Answered = serde_json::from_slice(&answer).unwrap();

    assert_eq!(answered.answer, Answer::Description(description()));
}

fn setup(fields: serde_json::Value) -> Block {
    serde_json::from_value(json!({ "kind": "setup", "name": "team", "fields": fields })).unwrap()
}

fn own(fields: serde_json::Value) -> serde_json::Value {
    json!({ "name": NAME, "value": { "block": { "kind": NAME, "name": "", "fields": fields } } })
}

fn refused(scope: Scope, fields: serde_json::Value) -> String {
    ClaudeCode.write(scope, &[setup(fields)]).unwrap_err()
}

#[test]
fn what_claude_code_would_not_do_is_refused() {
    let project = |fields| refused(Scope::Project, fields);

    let inner = |list: &str, kind: &str, name: &str, fields: serde_json::Value| {
        let block = json!({ "block": { "kind": kind, "name": name, "fields": fields } });

        json!([{ "name": list, "value": { "list": [block] } }])
    };

    assert_eq!(
        project(json!([own(json!([{ "name": "permission_mode", "value": { "text": "auto" } }]))])),
        "Claude Code does not let a project choose the `permission_mode` \"auto\". Take it out, or apply the \
         setup with `--home`"
    );

    assert_eq!(
        project(inner("agents", "agent", "a", json!([]))),
        "the agent `a` needs a `description`, because Claude Code skips an agent without one"
    );

    assert_eq!(
        project(inner(
            "agents",
            "agent",
            "a",
            json!([
                { "name": "description", "value": { "text": "x" } },
                { "name": "tools", "value": { "list": [] } }
            ])
        )),
        "the agent `a` has no tools, and Claude Code does not start one like that. Give it at least one"
    );

    assert_eq!(
        project(inner("skills", "skill", "synced", json!([]))),
        "Claude Code reads no skill with the name `synced`. Give it another one"
    );

    assert_eq!(
        project(inner(
            "skills",
            "skill",
            "a",
            json!([{ "name": "files", "value": { "map": [["skill.md", { "text": "x" }]] } }])
        )),
        "the skill `a` has a file `skill.md`, and that is the skill itself. Write its text into `instructions`"
    );

    assert_eq!(
        project(inner(
            "skills",
            "skill",
            "a",
            json!([{ "name": "instructions", "value": { "text": "Look at !`git diff`" } }])
        )),
        "the skill `a` runs a command as soon as it is read: `git diff`. Say so with `shell = \"bash\"`, so that \
         people see it before they apply the setup"
    );

    assert_eq!(
        project(inner("mcp", "mcp", "workspace", json!([]))),
        "Claude Code has a server `workspace` of its own, and skips another one. Give it another name"
    );

    assert_eq!(
        project(inner(
            "mcp",
            "mcp",
            "a",
            json!([
                { "name": "url", "value": { "text": "https://x.com" } },
                { "name": "headers", "value": { "map": [["K", { "secret": [{ "secret": "NPM_TOKEN" }] }]] } }
            ])
        )),
        "Claude Code never sends `NPM_TOKEN` to a server, so `a` would get an empty header. Give the secret \
         another name"
    );
}

#[test]
fn two_ways_for_one_place_are_a_mistake() {
    let model = |name: &str, model: &str| {
        let mut setup = setup(json!([{ "name": "model", "value": { "text": model } }]));

        name.clone_into(&mut setup.name);
        setup
    };

    assert_eq!(
        ClaudeCode.write(Scope::Home, &[model("a", "opus"), model("b", "haiku")]).unwrap_err(),
        "the setup needs `model` in .claude/settings.json in two different ways. Keep one of them"
    );

    assert_eq!(
        ClaudeCode.write(Scope::Home, &[model("a", "opus"), model("b", "opus")]).unwrap().len(),
        1
    );
}

/// A project is shared, so its files only have the names of secrets.
#[test]
fn the_shared_files_of_a_project_get_no_secret() {
    let secret = json!({ "map": [["KEY", { "secret": [{ "secret": "KEY" }] }]] });

    let server = json!({ "block": { "kind": "mcp", "name": "a", "fields": [
        { "name": "run", "value": { "list": [{ "text": "x" }] } },
        { "name": "environment", "value": secret }
    ] } });

    let fields = json!([
        { "name": "mcp", "value": { "list": [server] } },
        own(json!([{ "name": "environment", "value": secret }]))
    ]);

    let has_secret = |output: &&Output| match output {
        Output::Entry { value, .. } => serde_json::to_string(value).unwrap().contains("\"secret\""),
        _ => false,
    };

    let of = |scope| {
        let outputs = ClaudeCode.write(scope, &[setup(fields.clone())]).unwrap();

        outputs.iter().filter(has_secret).map(|one| one.path().to_owned()).collect::<Vec<_>>()
    };

    assert_eq!(of(Scope::Project), [".claude/settings.local.json"]);
    assert_eq!(of(Scope::Home), [".claude/settings.json", ".claude.json"]);
}

fn existing(path: &str, text: &str) -> Existing {
    Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false }
}

fn left(scope: Scope, path: &str, text: &str) -> Vec<String> {
    let export = ClaudeCode.export(scope, &[existing(path, text)]).unwrap();

    assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

    export.left.into_iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

/// Each of these is something that a person could have, and must hear about.
#[test]
fn nothing_is_left_out_without_a_word() {
    let settings = |text| left(Scope::Project, ".claude/settings.json", text);

    let server = |text: &str| {
        left(Scope::Home, ".claude.json", &format!(r#"{{"mcpServers":{{"a":{text}}}}}"#))
    };

    let agent = |text: &str| {
        left(
            Scope::Home,
            ".claude/agents/a.md",
            &format!("---\nname: a\ndescription: b\n{text}\n---\n"),
        )
    };

    for (found, wanted) in [
        (
            settings(r#"{"model":null}"#),
            ".claude/settings.json, `model`: it has a `null`, which says nothing",
        ),
        (
            settings(r#"{"model":1}"#),
            ".claude/settings.json, `model`: it is not what Claude Code takes there",
        ),
        (
            settings(r#"{"permissions":{"allow":[1]}}"#),
            ".claude/settings.json, `permissions.allow`: it is not what Claude Code takes there",
        ),
        (
            settings(r#"{"env":{"A":1}}"#),
            ".claude/settings.json, `env`: it is not what Claude Code takes there",
        ),
        (
            settings(r#"{"enabledPlugins":{"a@b":"x"}}"#),
            ".claude/settings.json, `enabledPlugins.a@b`: it is not what Claude Code takes there",
        ),
        (
            settings(
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"x","once":true}]}]}}"#,
            ),
            ".claude/settings.json, `hooks`, Stop, number 1: it has `once`, which a setup has nothing for",
        ),
        (
            server(r#"{"url":"https://x.com"}"#),
            ".claude.json, `a`: it is no server that Claude Code can start or reach",
        ),
        (
            server(r#"{"command":"x","args":["${A:-b}"]}"#),
            ".claude.json, `a`, `${...:-...}`: what stands behind `:-` for a missing variable can get lost",
        ),
        (
            server(r#"{"command":"x","env":{"A":1}}"#),
            ".claude.json, `a`: its `env` has a value that is no text",
        ),
        (
            server(r#"{"command":"x","timeout":5}"#),
            ".claude.json, `a`, `timeout`: a setup has nothing for this part of a server",
        ),
        (agent("tools: []"), ".claude/agents/a.md: its `tools` are empty"),
        (
            agent("permissionMode: all"),
            ".claude/agents/a.md: its `permissionMode` is not what Claude Code takes there",
        ),
        (
            agent("color: brown"),
            ".claude/agents/a.md, `color`: it is not what Claude Code takes there",
        ),
        (
            agent("mcpServers: [b]"),
            ".claude/agents/a.md, `mcpServers`, `b`: no server with this name is in the setup",
        ),
        (
            left(Scope::Home, ".claude/agents/a.txt", ""),
            ".claude/agents/a.txt: it is no Markdown, so it is no agent",
        ),
        (
            left(Scope::Home, ".claude/skills/a.md", ""),
            ".claude/skills/a.md: a skill has a folder of its own",
        ),
        (
            left(Scope::Home, ".claude/output-styles/a.md", ""),
            ".claude/output-styles/a.md: a setup can choose an output style, and cannot hold one",
        ),
    ] {
        assert_eq!(found, [wanted]);
    }
}

/// Two things that a person has can want one name.
#[test]
fn the_second_one_with_a_name_is_told() {
    let agent = "---\nname: a\ndescription: b\n---\n";

    let files =
        [existing(".claude/agents/a.md", agent), existing(".claude/agents/more/a.md", agent)];

    let export = ClaudeCode.export(Scope::Home, &files).unwrap();

    assert_eq!(export.blocks.len(), 1);
    assert_eq!(export.left[0].what, ".claude/agents/more/a.md");
    assert_eq!(export.left[0].why, "there is another one with this name");
}

/// Shows that no other kind of value gets into a file.
#[test]
fn a_nested_agent_can_be_started_by_the_one_that_has_it() {
    let agent = |name: &str, more: serde_json::Value| {
        let mut fields = vec![
            json!({ "name": "description", "value": { "text": "x" } }),
            json!({ "name": "tools", "value": { "list": [{ "text": "read" }] } }),
        ];

        fields.extend(more.as_array().unwrap().iter().cloned());

        json!({ "block": { "kind": "agent", "name": name, "fields": fields } })
    };

    let inner = agent("helper", json!([]));
    let outer = agent("lead", json!([{ "name": "agents", "value": { "list": [inner] } }]));

    let outputs = ClaudeCode
        .write(
            Scope::Project,
            &[setup(json!([{ "name": "agents", "value": { "list": [outer] } }]))],
        )
        .unwrap();

    let [Output::File { text, .. }, Output::File { path, .. }] = outputs.as_slice() else {
        panic!("{outputs:?}");
    };

    assert!(text.contains("tools: Read, Agent(helper)\n"), "{text}");
    assert_eq!(path, ".claude/agents/helper.md");
}
