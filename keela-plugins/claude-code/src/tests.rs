//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Proposal, Scope, Target, hide,
    samples, serve,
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

        let proposal = ClaudeCode.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    let [_, whole] = samples(&description());

    for scope in [Scope::Project, Scope::Home] {
        let outputs = ClaudeCode.write(scope, &whole).unwrap().outputs;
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

    assert_eq!(answered.answer, Answer::Description(description().into()));
}

fn setup(fields: serde_json::Value) -> Block {
    serde_json::from_value(json!({ "kind": "setup", "name": "team", "fields": fields })).unwrap()
}

fn own(fields: serde_json::Value) -> serde_json::Value {
    json!({ "name": NAME, "value": { "block": { "kind": NAME, "name": "", "fields": fields } } })
}

fn refused(scope: Scope, fields: serde_json::Value) -> String {
    ClaudeCode.write(scope, &[setup(fields)]).unwrap_err().to_string()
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
        project(inner(
            "hooks",
            "hook",
            "a",
            json!([
                { "name": "on", "value": { "text": "start" } },
                { "name": "run", "value": { "text": "x" } },
                { "name": "timeout", "value": { "duration": "-5" } }
            ])
        )),
        "the hook `a` has a `timeout` of -5 seconds, and nothing ends before it starts. Give it another one"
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
            json!([{
                "name": "files",
                "value": { "map": [[".Claude-Plugin/plugin.json", { "text": "{}" }]] }
            }])
        )),
        "the skill `a` has a file `.Claude-Plugin/plugin.json`, and Claude Code loads what is in a \
         `.claude-plugin` by itself, with commands that nobody is asked about. Take it out, and give a skill in \
         there to the setup"
    );

    assert!(
        project(inner(
            "skills",
            "skill",
            "a",
            json!([{
                "name": "files",
                "value": { "map": [["b/.Claude/skills/z/SKILL.md", { "text": "x" }]] }
            }])
        ))
        .contains("loads what is in a `.claude` by itself")
    );

    assert_eq!(
        project(inner(
            "skills",
            "skill",
            "a",
            json!([{ "name": "files", "value": { "map": [["b/.git/config", { "text": "x" }]] } }])
        )),
        "the skill `a` has a file `b/.git/config` of a Git repository, and Git runs commands that one names, also \
         when somebody only looks at it. Take the repository out"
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
        ClaudeCode
            .write(Scope::Home, &[model("a", "opus"), model("b", "haiku")])
            .unwrap_err()
            .to_string(),
        "the setup needs `model` in .claude/settings.json in two different ways. Keep one of them"
    );

    assert_eq!(
        ClaudeCode
            .write(Scope::Home, &[model("a", "opus"), model("b", "opus")])
            .unwrap()
            .outputs
            .len(),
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
        let outputs = ClaudeCode.write(scope, &[setup(fields.clone())]).unwrap().outputs;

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

/// What can run, and what holds something back, is never only a number.
#[test]
fn a_risky_setting_does_not_hide_behind_unknown_ones() {
    let many: String = (0..200).map(|number| format!(r#""a{number}":1,"#)).collect();

    let settings = left(
        Scope::Project,
        ".claude/settings.json",
        &format!(
            r#"{{{many}"apiKeyHelper":"x","enableAllProjectMcpServers":true,"sandbox":{{"excludedCommands":["x"]}},
            "hooks":{{"Other":[]}}}}"#
        ),
    );

    for (place, key) in
        [(0, "apiKeyHelper"), (1, "enableAllProjectMcpServers"), (2, "sandbox.excludedCommands")]
    {
        let wanted = format!(".claude/settings.json, `{key}`: it ");

        assert!(settings[place].starts_with(&wanted), "{}", settings[place]);
    }

    assert_eq!(
        settings[3],
        ".claude/settings.json, `hooks`, Other: a setup has no event like this"
    );

    assert_eq!(
        settings.last().unwrap(),
        ".claude/settings.json, 100 more: a setup has nothing for this setting"
    );

    let server = left(
        Scope::Home,
        ".claude.json",
        &format!(
            r#"{{"mcpServers":{{"a":{{{many}"type":"http","url":"https://x.com","headersHelper":"x"}}}}}}"#
        ),
    );

    assert!(server[0].starts_with(".claude.json, `a`, `headersHelper`: it runs a command"));

    let fields: String = (0..200).map(|number| format!("a{number}: 1\n")).collect();

    let skill = left(
        Scope::Home,
        ".claude/skills/a/SKILL.md",
        &format!("---\ndescription: b\n{fields}hooks: {{}}\n---\n"),
    );

    assert!(skill[0].contains("`hooks`: they run commands"), "{}", skill[0]);
}

/// A setting that matters has a reason of its own, so that no number of others hides it.
#[test]
fn a_setting_that_matters_says_why() {
    let many: String = (0..200).map(|number| format!(r#""a{number}":1,"#)).collect();

    for (why, keys) in [
        ("it runs a command", "subagentStatusLine processWrapper"),
        (
            "it has a say in what can run or what people are asked",
            "appendPlugins prependPlugins crossSessionInbound disableBundledSkills \
             disableClaudeAiConnectors disableRemoteControl disableRemotePreviewScripts \
             isolatePeerMachines skipWebFetchPreflight syncClaudeAiPlugins syncClaudeAiSkills \
             useAutoModeDuringPlan worktree",
        ),
        (
            "it says where the work goes or who can reach it",
            "forceLoginGatewayUrl modelOverrides remote remoteControlAtStartup sshConfigs",
        ),
        (
            "it changes which instructions Claude gets",
            "autoMemoryDirectory claudeMd claudeMdExcludes includeGitInstructions",
        ),
        ("it says how people sign in", "forceLoginMethod forceLoginOrgUUID"),
        ("it has the answers that plugins got", "pluginConfigs"),
    ] {
        for key in keys.split_whitespace() {
            let found =
                left(Scope::Home, ".claude/settings.json", &format!(r#"{{{many}"{key}":"x"}}"#));

            let wanted = format!(".claude/settings.json, `{key}`: {why}");

            assert!(found[0].starts_with(&wanted), "{key}: {}", found[0]);
        }
    }

    let server = left(
        Scope::Home,
        ".claude.json",
        &format!(
            r#"{{"mcpServers":{{"a":{{{many}"type":"http","url":"https://x.com","oauth":{{"clientId":"x"}}}}}}}}"#
        ),
    );

    assert!(server[0].contains("`oauth`: it says how Claude Code signs in there"), "{}", server[0]);
}

/// Each of these is something that a person could have, and must hear about.
#[test]
fn nothing_is_left_out_without_a_word() {
    let settings = |text| left(Scope::Project, ".claude/settings.json", text);

    let server = |text: &str| {
        left(Scope::Home, ".claude.json", &format!(r#"{{"mcpServers":{{"a":{text}}}}}"#))
    };

    let skill = |text: &str| {
        left(
            Scope::Home,
            ".claude/skills/a/SKILL.md",
            &format!("---\ndescription: b\n{text}\n---\n"),
        )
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
            agent("tools: Read, mcp__b__find\nmcpServers: b"),
            ".claude/agents/a.md, `mcpServers`: it is no list of servers",
        ),
        (
            agent("hooks:\n  Stop:\n    - matcher: 5\n      hooks: []"),
            ".claude/agents/a.md, `hooks`, Stop, group 1: its `matcher` is no text",
        ),
        (
            settings(r#"{"hooks":[1]}"#),
            ".claude/settings.json, `hooks`, all of them: they have no names of events",
        ),
        (
            settings(
                r#"{"hooks":{"PreToolUse":[{"matcher":["Bash"],"hooks":[{"type":"command","command":"x"}]}]}}"#,
            ),
            ".claude/settings.json, `hooks`, PreToolUse, group 1: its `matcher` is no text",
        ),
        (
            settings(r#"{"hooks":{"Stop":[{"hooks":{"type":"command","command":"x"}}]}}"#),
            ".claude/settings.json, `hooks`, Stop, group 1: it has no list of `hooks`",
        ),
        (
            settings(
                r#"{"hooks":{"Stop":[{"if":"Bash","hooks":[{"type":"command","command":"x"}]}]}}"#,
            ),
            ".claude/settings.json, `hooks`, Stop, group 1: it has `if`, which a setup has nothing for",
        ),
        (
            settings(r#"{"enabledPlugins":["a@b"]}"#),
            ".claude/settings.json, `enabledPlugins`: it is not what Claude Code takes there",
        ),
        (
            settings(r#"{"includeCoAuthoredBy":false}"#),
            ".claude/settings.json, `includeCoAuthoredBy`: it is an older setting. Write `commit_attribution = \
             \"\"` and `pull_request_attribution = \"\"` instead",
        ),
        (
            left(Scope::Project, ".mcp.json", r#"{"mcpServers":[]}"#),
            ".mcp.json, `mcpServers`: it has no names of servers",
        ),
        (
            left(Scope::Project, ".claude/settings.local.json", r#"{"env":[]}"#),
            ".claude/settings.local.json, `env`: it is not what Claude Code takes there",
        ),
        (
            left(Scope::Home, ".claude/rules/a.md", "---\npaths: [\"x\"]\n---\nText\n"),
            ".claude/rules/a.md: it is only for some files, and the instructions of a setup are for all",
        ),
        (
            skill("allowed-tools: Read\ndisallowed-tools: 5"),
            ".claude/skills/a/: its `disallowed-tools` is not what Claude Code takes there",
        ),
        (
            skill("disable-model-invocation: maybe"),
            ".claude/skills/a/: its `disable-model-invocation` is not what Claude Code takes there",
        ),
        (
            skill("allowed-tools: Read\nhooks:\n  Stop: []"),
            ".claude/skills/a/: it has `hooks`, which a setup has nothing for, and they can hold back its \
             `allowed-tools`",
        ),
        (
            left(Scope::Home, ".claude/skills/a/.claude-plugin/plugin.json", "{}"),
            ".claude/skills/a/: it has a `.claude-plugin` inside, which Claude Code loads by itself, with \
             commands that a setup cannot show",
        ),
        (
            left(Scope::Home, ".claude/skills/a/b/.Git/config", "x"),
            ".claude/skills/a/: it has `b/.Git/config` of a Git repository inside, and Git runs commands that one \
             names, which a setup cannot show",
        ),
        (
            left(Scope::Home, ".claude/skills/a/b/.CLAUDE/skills/z/SKILL.md", "x"),
            ".claude/skills/a/: it has a `.claude` inside, which Claude Code loads by itself, with commands that \
             a setup cannot show",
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
        .unwrap()
        .outputs;

    let [Output::File { text, .. }, Output::File { path, .. }] = outputs.as_slice() else {
        panic!("{outputs:?}");
    };

    assert!(text.contains("tools: Read, Agent(helper)\n"), "{text}");
    assert_eq!(path, ".claude/agents/helper.md");
}

fn fields(path: &str, text: &str) -> serde_json::Value {
    let export = ClaudeCode.export(Scope::Home, &[existing(path, text)]).unwrap();

    assert_eq!(export.blocks.len(), 1, "{:?}", export.left);

    serde_json::to_value(&export.blocks[0]).unwrap()
}

/// An agent must not come back with more than it had.
#[test]
fn an_agent_gets_a_server_only_with_all_of_its_tools() {
    let file = |tools: &str| {
        let agent =
            format!("---\nname: a\ndescription: b\ntools: {tools}\nmcpServers: [gh]\n---\n");
        let servers = r#"{"mcpServers":{"gh":{"command":"gh-server"}}}"#;
        let files = [existing(".claude/agents/a.md", &agent), existing(".claude.json", servers)];
        let export = ClaudeCode.export(Scope::Home, &files).unwrap();
        let outputs = ClaudeCode.write(Scope::Home, &export.blocks).unwrap().outputs;

        let written = outputs.into_iter().find_map(|output| match output {
            Output::File { text, .. } => text.lines().nth(3).map(str::to_owned),
            _ => None,
        });

        (written.unwrap(), export.left.into_iter().map(|left| left.why).collect::<Vec<_>>())
    };

    for tools in ["Read", "Read, mcp__gh__find"] {
        let why = "its `tools` do not have `mcp__gh__*`, and a setup would give it all tools of the server";

        assert_eq!(file(tools), (format!("tools: {tools}"), vec![why.to_owned()]));
    }

    assert_eq!(file("Read, mcp__gh__*"), ("tools: Read, mcp__gh__*".to_owned(), Vec::new()));
}

#[test]
fn other_ways_to_write_a_value_are_read() {
    let manual = fields(".claude/settings.json", r#"{"permissions":{"defaultMode":"manual"}}"#);

    assert!(manual.to_string().contains(r#"{"text":"default"}"#), "{manual}");

    let agent = fields(
        ".claude/agents/a.md",
        "---\nname: a\ndescription: b\npermissionMode: manual\n---\n",
    );

    assert!(agent.to_string().contains(r#"{"text":"default"}"#), "{agent}");

    let skill = fields(
        ".claude/skills/a/SKILL.md",
        "---\ndescription: b\ndisable-model-invocation: \"true\"\nuser-invocable: 'false'\n---\n",
    );

    assert!(skill.to_string().contains(r#"{"bool":true}"#), "{skill}");
    assert!(skill.to_string().contains(r#"{"bool":false}"#), "{skill}");
}

#[test]
fn a_rule_without_paths_is_for_everything() {
    let rule = existing(".claude/rules/a.md", "---\ndescription: b\n---\nBe kind.\n");
    let export = ClaudeCode.export(Scope::Home, &[rule]).unwrap();

    assert!(serde_json::to_string(&export.blocks).unwrap().contains("Be kind."));
    assert_eq!(export.left[0].what, ".claude/rules/a.md, `description`");
    assert_eq!(export.left[0].why, "a setup has nothing for this field of a rule");
}

#[test]
fn the_options_of_one_block_stand_together() {
    let mut blocks: Vec<_> = description().options.into_iter().map(|option| option.of).collect();

    blocks.dedup();

    assert_eq!(blocks, ["setup", "agent", "skill", "hook"]);
}

#[test]
fn a_model_on_two_lines_stays_one_value() {
    let model = json!({ "name": "model", "value": { "text": "one\ntwo = 3" } });
    let outputs = ClaudeCode.write(Scope::Project, &[setup(json!([model]))]).unwrap().outputs;
    let outputs = serde_json::to_value(outputs).unwrap();

    let entries = outputs.as_array().unwrap().iter().map(|output| &output["entry"]);
    let written: Vec<_> = entries.filter(|entry| entry["key"] == json!(["model"])).collect();

    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["value"], json!({ "text": "one\ntwo = 3" }));
}

/// What the settings of a person get when a setup says these things about Claude Code.
fn at_home(fields: serde_json::Value) -> Vec<Output> {
    ClaudeCode.write(Scope::Home, &[setup(json!([own(fields)]))]).unwrap().outputs
}

#[test]
fn claude_code_stays_at_the_version_that_a_setup_installs() {
    let version = json!({ "name": "version", "value": { "text": "2.1.358" } });

    let variables = |value: &str| {
        let map = json!([["DISABLE_UPDATES", { "text": value }]]);

        json!({ "name": "environment", "value": { "map": map } })
    };

    assert_eq!(description().mistakes(), Vec::<String>::new());
    assert_eq!(at_home(json!([])), []);
    assert_eq!(at_home(json!([version])), at_home(json!([variables("1")])));
    assert_eq!(at_home(json!([version])).len(), 1);

    assert_eq!(
        at_home(json!([version, variables("0")])),
        at_home(json!([variables("0")])),
        "somebody can decide otherwise"
    );

    let project = ClaudeCode.write(Scope::Project, &[setup(json!([own(json!([version]))]))]);

    assert_eq!(project.unwrap().outputs, [], "a team shares these settings");
}
