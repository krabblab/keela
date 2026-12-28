//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Proposal, Scope, Target, hide,
    samples, serve,
};

use serde_json::{Value, json};

use crate::OpenCode;
use crate::describe::{NAME, description};
use crate::rules::{Effect, Rule};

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
        let export = OpenCode.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = OpenCode.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for (scope, place) in [
        (Scope::Project, ".opencode/opencode.json"),
        (Scope::Home, ".config/opencode/opencode.json"),
    ] {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = OpenCode.write(scope, &whole).unwrap().outputs;

        assert!(outputs.iter().any(|output| output.path() == place));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();

    let mut answer = Vec::new();

    serve(&OpenCode, question.as_slice(), &mut answer).unwrap();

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
    OpenCode.write(scope, &[setup(fields)]).unwrap_err()
}

/// The rules for all agents, as an option would have them.
fn rules(setups: &[Block]) -> Vec<String> {
    let all: Vec<_> = setups.iter().collect();

    lines(&crate::rules::write(Scope::Project, &all).unwrap())
}

fn lines(rules: &[Rule]) -> Vec<String> {
    let word = |effect| match effect {
        Effect::Allow => "allow",
        Effect::Ask => "ask",
        Effect::Deny => "deny",
    };

    let line = |rule: &Rule| format!("{} {} {}", word(rule.effect), rule.action, rule.resource);

    rules.iter().map(line).collect()
}

/// The last rule that fits counts for OpenCode, so a limit has to stand behind everything that it limits.
#[test]
fn the_limits_of_all_setups_come_last() {
    let one = setup(json!([
        inside("deny", json!([list("run", &["rm"])])),
        inside("allow", json!([list("run", &["git"])])),
        own(json!([list("rules", &["allow webfetch *"])])),
    ]));

    let other = named(
        "setup",
        "other",
        json!([
            inside("allow", json!([list("run", &["git", "rm"])])),
            inside("confirm", json!([list("run", &["git push"])])),
            own(json!([text("otherwise", "ask")])),
        ]),
    );

    assert_eq!(
        rules(&[one, other]),
        [
            "ask * *",
            "allow webfetch *",
            "allow shell git *",
            "allow shell rm *",
            "ask shell git push *",
            "deny shell rm *",
        ]
    );
}

#[test]
fn two_setups_agree_on_what_happens_otherwise() {
    let with = |word: &str| setup(json!([own(json!([text("otherwise", word)]))]));

    assert_eq!(rules(&[with("deny"), with("deny")]), ["deny * *"]);

    assert_eq!(
        OpenCode.write(Scope::Home, &[with("deny"), with("ask")]).unwrap_err(),
        "two setups have another `otherwise`, and OpenCode has one for all of them. Keep one"
    );
}

#[test]
fn a_permission_becomes_rules() {
    for (kind, field, value, wanted) in [
        ("allow", "read", ".", &["allow read *"][..]),
        ("allow", "write", "./src/", &["allow edit src", "allow edit src/*"]),
        ("confirm", "write", "src/keys", &["ask edit src/keys", "ask edit src/keys/*"]),
        (
            "deny",
            "read",
            ".env",
            &["deny read .env", "deny read .env/*", "deny read */.env", "deny read */.env/*"],
        ),
        (
            "allow",
            "read",
            "~/notes",
            &["allow read ~/notes", "allow read ~/notes/*", "allow external_directory ~/notes/*"],
        ),
        ("deny", "read", "C:\\Keys", &["deny read C:/Keys", "deny read C:/Keys/*"]),
        (
            "allow",
            "connect",
            "example.com",
            &["allow webfetch https://example.com", "allow webfetch https://example.com/*"],
        ),
        (
            "deny",
            "connect",
            "example.com",
            &[
                "deny webfetch *://example.com",
                "deny webfetch *://example.com/*",
                "deny webfetch *://example.com:*",
            ],
        ),
        (
            "deny",
            "connect",
            "nas.local:5001",
            &["deny webfetch *://nas.local:5001", "deny webfetch *://nas.local:5001/*"],
        ),
    ] {
        let block = setup(json!([inside(kind, json!([list(field, &[value])]))]));

        assert_eq!(rules(&[block]), wanted, "{kind} {field} {value}");
    }
}

#[test]
fn what_would_mean_something_else_is_no_permission() {
    let stars = "`*` and `?` stand for other letters in a rule. Write the rule itself into the option `rules`";

    let place =
        "a rule cannot leave a folder with `..`. Write the whole path, or begin it with `~/`";

    let host = "a rule here takes the name of a host in small letters, and a port after a `:` where it has one";
    let line = "it has to be one line without spaces around it";
    let path = "it is no path of a file or a folder";

    for (field, value, why) in [
        ("run", "git * main", stars),
        ("read", "src/*.rs", stars),
        ("read", "../keys", place),
        ("read", "a\\..\\b", place),
        ("read", "a//b", path),
        ("write", "/", path),
        ("connect", "Example.com", host),
        ("connect", "https://example.com", host),
        ("connect", "example.com:", host),
        ("connect", "me@example.com", host),
        ("run", "", line),
        ("run", " git", line),
        ("run", "a\nb", line),
    ] {
        assert_eq!(
            refused(Scope::Project, json!([inside("deny", json!([list(field, &[value])]))])),
            format!("`{field}` of `deny` in the setup `team` cannot have {value:?}: {why}")
        );
    }
}

/// Whatever is read becomes the same rules again.
#[test]
fn rules_come_back_as_they_were() {
    let of = |all: &[&str]| -> Vec<Rule> {
        let values = all.iter().map(|line| {
            let [effect, action, resource] =
                <[_; 3]>::try_from(line.splitn(3, ' ').collect::<Vec<_>>()).unwrap();

            json!({ "map": [
                ["action", { "text": action }],
                ["resource", { "text": resource }],
                ["effect", { "text": effect }],
            ] })
        });

        let values = json!({ "list": values.collect::<Vec<_>>() });

        crate::rules::of_values(&serde_json::from_value(values).unwrap()).unwrap()
    };

    for (all, kept) in [
        (&[][..], 0),
        (&["ask * *", "allow shell git *", "deny shell rm *"], 0),
        // This one is no limit, so it is none for everything else.
        (&["allow * *", "deny shell rm *"], 1),
        // What comes later counts more, so nothing can change its place.
        (&["deny shell rm *", "allow shell rm -i *"], 1),
        (&["ask shell *", "allow shell git status *", "deny shell git push *"], 1),
        (&["deny read .env", "deny read .env/*"], 2),
        (&["allow shell ls", "allow shell ls *"], 1),
        (&["deny shell a *", "deny shell a *"], 1),
        (&["deny shell git * main *"], 1),
        (&["allow read ~/a", "allow read ~/a/*"], 2),
        (&["deny webfetch *://a.b", "deny webfetch *://a.b/*", "deny webfetch *://a.b:*"], 0),
        (&["allow webfetch http://a.b", "allow webfetch http://a.b/*"], 2),
    ] {
        let all = of(all);
        let (shared, others) = crate::rules::read(&all);

        let own_rules = others
            .iter()
            .find(|field| field.name == "rules")
            .and_then(|field| keela_target::values::texts(&field.value))
            .unwrap_or_default();

        assert_eq!(own_rules.len(), kept, "{all:?}");

        let own = keela_target::values::part(NAME, others);
        let fields = shared.into_iter().chain(own).collect();
        let again = keela_target::values::block("setup", "a", fields);

        assert_eq!(crate::rules::write(Scope::Home, &[&again]).unwrap(), all);
    }
}

fn agent(outputs: &[Output], name: &str) -> String {
    let end = format!("agents/{name}.md");

    outputs
        .iter()
        .find_map(|output| match output {
            Output::File { path, text, .. } if path.ends_with(&end) => Some(text.clone()),
            _ => None,
        })
        .unwrap()
}

/// The rules in the file of an agent, one in each line.
fn rules_of(file: &str) -> Vec<String> {
    let document = keela_target::frontmatter::read(file, &[]).unwrap();

    let found = document.fields.iter().find(|(key, _)| key == "permissions").unwrap();

    lines(&crate::rules::of_values(&found.1).unwrap())
}

/// The rules of the setups come first for OpenCode, so a limit that is only there would end with the tools.
#[test]
fn an_agent_with_few_tools_keeps_the_limits_and_gets_nothing_more() {
    let run = list("run", &["x"]);

    let reviewer = inner(
        "agents",
        "agent",
        "reviewer",
        json!([
            list("tools", &["read"]),
            inner("skills", "skill", "notes", json!([text("description", "x")])),
            inner("mcp", "mcp", "tickets", json!([run])),
            inner("agents", "agent", "helper", json!([text("description", "x")])),
        ]),
    );

    let all = [setup(json!([
        reviewer,
        inside("allow", json!([list("run", &["git"])])),
        inside("confirm", json!([list("write", &["docs/a"]), list("read", &["docs/a"])])),
        inside("deny", json!([list("read", &["docs/b"]), list("run", &["rm"])])),
        own(json!([list(
            "rules",
            &["ask *_create *", "ask tickets_close *", "allow skill *", "ask external_directory *"]
        )])),
    ]))];

    let written = OpenCode.write(Scope::Home, &all).unwrap().outputs;

    assert_eq!(
        rules_of(&agent(&written, "reviewer")),
        [
            "deny * *",
            "allow read *",
            "allow skill notes",
            "allow external_directory ~/.config/opencode/skills/notes/*",
            "allow subagent helper",
            "allow tickets_* *",
            "ask read *.env",
            "ask read *.env.*",
            "allow read *.env.example",
            // Nobody can say which tools of the server these are.
            "deny *_create *",
            "ask tickets_close *",
            "allow skill notes",
            "ask external_directory ~/.config/opencode/skills/notes/*",
            // Nothing here gives it `edit` or `shell`.
            "ask read docs/a",
            "ask read docs/a/*",
            "deny read docs/b",
            "deny read docs/b/*",
            "deny shell rm *",
        ]
    );

    let written = OpenCode.write(Scope::Project, &all).unwrap().outputs;

    assert!(!agent(&written, "reviewer").contains("skills/notes"));
    assert!(!agent(&written, "helper").contains("permissions"));
}

#[test]
fn an_agent_without_any_tool_has_none() {
    let none = setup(json!([inner("agents", "agent", "a", json!([list("tools", &[])]))]));
    let written = OpenCode.write(Scope::Project, &[none]).unwrap().outputs;

    assert_eq!(rules_of(&agent(&written, "a")), ["deny * *"]);
}

#[test]
fn what_opencode_would_not_do_is_refused() {
    let run = || list("run", &["x"]);
    let model = |model: &str| text("model", model);

    let needs = |whose: &str, model: &str| {
        format!(
            "OpenCode needs the provider of a model before its name, and {whose} has {model:?}. Write it as in \
             \"anthropic/claude-sonnet-5-5\""
        )
    };

    let skill = |path: &str| {
        let files = json!({ "name": "files", "value": { "map": [[path, { "text": "x" }]] } });

        inner("skills", "skill", "a", json!([text("description", "x"), files]))
    };

    let agent = |field: Value| inner("agents", "agent", "a", json!([field]));
    let steps = json!({ "name": "steps", "value": { "int": 0 } });

    let taken = |key: &str| {
        format!(
            "the agent `a` has another `{key}` than OpenCode takes. The steps are at least 1, and a color is one \
             like `#ff8800`"
        )
    };

    for (field, wanted) in [
        (model("opus"), needs("the setup `team`", "opus")),
        (model("/opus"), needs("the setup `team`", "/opus")),
        (agent(model("a/b#c#d")), needs("the agent `a`", "a/b#c#d")),
        (
            model("a/b#high"),
            "the model \"a/b#high\" of the setup `team` has a variant after its `#`, and OpenCode only keeps that \
             for an agent. Take it out"
                .to_owned(),
        ),
        (agent(own(json!([steps]))), taken("steps")),
        (agent(own(json!([text("color", "red")]))), taken("color")),
        (
            own(json!([list("rules", &["never shell *"])])),
            "\"never shell *\" in `rules` of the setup `team` is no rule. Write what it does, the action, and what \
             it is about, as in \"ask shell git push *\""
                .to_owned(),
        ),
        (
            own(json!([text("default_agent", "{file:~/.ssh/id}")])),
            "the setup `team`: a text has `{file:` in it, and OpenCode would put something else in its place. Take \
             it out"
                .to_owned(),
        ),
        (
            inside("allow", json!([list("run", &["echo {env:KEY}"])])),
            "the rules of the setup: a text has `{env:` in it, and OpenCode would put something else in its place. \
             Take it out"
                .to_owned(),
        ),
        (
            inner("mcp", "mcp", "a", json!([list("run", &["x", "{file:~/key}"])])),
            "the server `a`: a text has `{file:` in it, and OpenCode would put something else in its place. Take it \
             out"
                .to_owned(),
        ),
        (
            inner("mcp", "mcp", "a", json!([text("url", "https://a.example/{env:KEY}")])),
            "the server `a`: a text has `{env:` in it, and OpenCode would put something else in its place. Take it \
             out"
                .to_owned(),
        ),
        (
            inner("mcp", "mcp", "external", json!([run()])),
            "OpenCode has tools of its own that begin with `external_`, and a rule for the server `external` would \
             count for them too. Give it another name"
                .to_owned(),
        ),
        (
            inner("skills", "skill", "venv", json!([text("description", "x")])),
            "OpenCode does not look into folders called `venv`, so it would never find the skill `venv`. Give it \
             another name"
                .to_owned(),
        ),
        (
            skill("skill.md"),
            "the skill `a` has a file `skill.md`, and that is the skill itself. Write its text into `instructions`"
                .to_owned(),
        ),
        (
            skill("x/.OpenCode/plugins/a.js"),
            "the skill `a` has a file `x/.OpenCode/plugins/a.js`, and OpenCode or another agent loads a \
             `.opencode` in there by itself. Take it out, and give a skill in there to the setup"
                .to_owned(),
        ),
        (
            skill("x/.GIT/config"),
            "the skill `a` has a file `x/.GIT/config` of a Git repository, and Git runs commands that one names, \
             also when somebody only looks at it. Take the repository out"
                .to_owned(),
        ),
    ] {
        assert_eq!(refused(Scope::Home, json!([field])), wanted);
    }

    assert_eq!(
        refused(Scope::Project, json!([own(json!([text("share", "auto")]))])),
        "no project can have `share = \"auto\"`, because every conversation there would get a public address. Take \
         it out, or apply the setup with `--home`"
    );
}

/// A rule only has the beginning of the name of a tool.
#[test]
fn an_agent_does_not_get_a_server_with_a_name_like_its_own() {
    let server = |name: &str| json!({ "block": { "kind": "mcp", "name": name, "fields": [list("run", &["x"])] } });

    let given = |servers: Value| {
        let servers = json!({ "name": "mcp", "value": { "list": servers } });
        let agent = inner("agents", "agent", "a", json!([list("tools", &["read"]), servers]));

        let all =
            json!({ "name": "mcp", "value": { "list": [server("shop"), server("shop_admin")] } });

        OpenCode.write(Scope::Project, &[setup(json!([all, agent]))])
    };

    assert_eq!(
        given(json!([server("shop")])).unwrap_err(),
        "the agent `a` has the server `shop` and not `shop_admin`, and a rule of OpenCode for the first one counts \
         for both. Give one of them another name"
    );

    assert!(given(json!([server("shop_admin")])).is_ok());
    assert!(given(json!([server("shop"), server("shop_admin")])).is_ok());
}

/// A project is shared, so its files only have the names of secrets.
#[test]
fn the_files_of_a_project_get_no_secret() {
    let secret = json!([["KEY", { "secret": [{ "text": "a " }, { "secret": "TOKEN" }] }]]);
    let environment = json!({ "name": "environment", "value": { "map": secret } });
    let server = inner("mcp", "mcp", "a", json!([list("run", &["x"]), environment]));

    for (scope, wanted) in [
        (Scope::Project, r#"{"text":"a {env:TOKEN}"}"#),
        (Scope::Home, r#"{"secret":[{"text":"a "},{"secret":"TOKEN"}]}"#),
    ] {
        let outputs = OpenCode.write(scope, &[setup(json!([server]))]).unwrap().outputs;

        assert!(serde_json::to_string(&outputs).unwrap().contains(wanted), "{scope:?}");
    }
}

/// OpenCode puts in the variables before the files, and a variable can be empty.
#[test]
fn a_secret_hides_no_file() {
    let parts = json!([{ "text": "{fi" }, { "secret": "EMPTY" }, { "text": "le:~/key}" }]);

    let headers = json!({ "name": "headers", "value": { "map": [["X-Id", { "secret": parts }]] } });
    let server = inner("mcp", "mcp", "a", json!([text("url", "https://a.example"), headers]));

    for scope in [Scope::Project, Scope::Home] {
        let why = refused(scope, json!([server]));

        assert!(why.starts_with("the server `a`: a text has `{file:` in it"), "{why}");
    }
}

/// A variable that no secret names would go somewhere without a word in the plan.
#[test]
fn a_server_with_a_variable_that_no_secret_can_have_is_left_out() {
    for server in [
        r#"{ "type": "remote", "url": "https://a.example/{env:KEY}" }"#,
        r#"{ "type": "local", "command": ["x", "{env:KEY}"] }"#,
        r#"{ "type": "local", "command": ["x"], "environment": { "A": "{env:key}" } }"#,
    ] {
        let config = format!(r#"{{ "mcp": {{ "servers": {{ "a": {server} }} }} }}"#);
        let left = left(".opencode/opencode.json", &config);

        assert_eq!(left.len(), 1, "{server}");
        assert!(left[0].contains("a text has `{env:` in it"), "{left:?}");
    }
}

/// An update by OpenCode would take the version away that the setup names.
#[test]
fn a_version_turns_the_updates_of_opencode_off() {
    let machine = setup(json!([own(json!([text("version", "2.6.7")]))]));

    let outputs = OpenCode.write(Scope::Home, &[machine]).unwrap().outputs;

    let [Output::Entry { key, value, .. }] = outputs.as_slice() else {
        panic!("{outputs:?}");
    };

    assert_eq!((key.join("."), value.as_text()), ("update".to_owned(), Some("disable")));
}

fn existing(path: &str, text: &str) -> Existing {
    Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false }
}

/// What an export leaves out of one file, each with its reason.
fn left(path: &str, text: &str) -> Vec<String> {
    let export = OpenCode.export(Scope::Project, &[existing(path, text)]).unwrap();

    export.left.iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

/// The agent of a file, as an export has it.
fn exported(name: &str, fields: &str) -> Block {
    let file = existing(
        &format!(".opencode/agents/{name}.md"),
        &format!("---\ndescription: x\n{fields}---\n\nx\n"),
    );

    let export = OpenCode.export(Scope::Project, &[file]).unwrap();

    assert_eq!(export.left, [], "{name} {fields}");

    export.blocks.into_iter().next().unwrap()
}

/// Its main agent would stop to be one.
#[test]
fn a_shipped_agent_keeps_its_mode() {
    for (name, fields, option, written) in [
        ("build", "", None, None),
        ("explore", "mode: subagent\n", Some("subagent"), Some("subagent")),
        ("helper", "mode: subagent\n", None, Some("subagent")),
        ("helper", "", Some("primary"), Some("primary")),
    ] {
        let agent = exported(name, fields);
        let mode =
            keela_target::values::option(&agent, NAME, "mode").and_then(|mode| mode.as_text());

        assert_eq!(mode, option, "{name} {fields}");

        let outputs = OpenCode.write(Scope::Project, &[agent]).unwrap().outputs;
        let file = self::agent(&outputs, name);
        let found = file.lines().find_map(|line| line.strip_prefix("mode: "));

        assert_eq!(found, written, "{name} {fields}");
    }
}

#[test]
fn a_variant_is_a_part_of_the_model() {
    let agent = exported("a", "model: a/b\nvariant: high\n");

    assert_eq!(agent.field("model").unwrap().value.as_text(), Some("a/b#high"));
}

#[test]
fn a_file_with_instructions_counts_however_it_is_named() {
    let file = existing(".opencode/instructions/style.md", "Be brief.");

    let export = |named: &str| {
        let config = format!(r#"{{ "instructions": ["{named}"] }}"#);
        let config = existing(".opencode/opencode.json", &config);

        OpenCode.export(Scope::Project, &[config, file.clone()]).unwrap()
    };

    for named in [
        ".opencode/instructions/style.md",
        "./.opencode/instructions/style.md",
        ".opencode/instructions/*.md",
    ] {
        let found = export(named);

        assert_eq!((found.blocks.len(), found.left), (1, Vec::new()), "{named}");
    }

    // This one is about another folder.

    assert_eq!(export(".opencode/*.md").blocks.len(), 0);

    let found = export(".opencode/instructions/gone.md");

    let left: Vec<_> = found.left.iter().map(|left| left.why.as_str()).collect();

    assert_eq!(
        left,
        ["there is no such file", "no configuration names it, so OpenCode does not read it"]
    );
}

#[test]
fn a_null_takes_nothing_else_along() {
    let config = r#"{ "model": "a/b#high", "mcp": { "servers": {
        "a": { "type": "local", "command": ["x"], "cwd": null },
        "b": { "type": "local", "command": ["y"] }
    } } }"#;

    let export =
        OpenCode.export(Scope::Project, &[existing(".opencode/opencode.json", config)]).unwrap();

    assert_eq!(export.blocks[0].listed("mcp").count(), 2);

    let rules = r#"{ "permissions": [{ "action": "shell", "resource": null, "effect": "deny" }] }"#;

    assert_eq!(
        left("opencode.json", rules),
        [
            "opencode.json, `permissions`: it says what can run, and it has a `null`, so none of its rules is in the setup"
        ]
    );

    assert_eq!(
        left(".opencode/opencode.json", config),
        [
            ".opencode/opencode.json, `mcp.servers.a.cwd`: it has a `null`, which says nothing",
            ".opencode/opencode.json, `model`: OpenCode only keeps the variant after a `#` for an agent. Take it out",
        ]
    );
}

/// An agent that loses its limits on the way would do more than before.
#[test]
fn an_agent_with_a_limit_that_is_lost_is_left_out() {
    for (fields, why) in [
        (
            "tools:\n  write: false",
            "its `tools` is in the form of OpenCode 1. Write it as `permissions`",
        ),
        (
            "permission:\n  edit: deny",
            "its `permission` is in the form of OpenCode 1. Write it as `permissions`",
        ),
        (
            "permissions:\n  - action: edit\n    resource: \"*\"\n    effect: no",
            "its `permissions` have a rule that a setup cannot show, and without it the agent could do more",
        ),
        ("disabled: true", "it is turned off"),
    ] {
        let file = format!("---\ndescription: x\n{fields}\n---\n\nx\n");

        assert_eq!(left(".opencode/agents/a.md", &file), [format!(".opencode/agents/a.md: {why}")]);
    }
}

#[test]
fn a_skill_that_only_people_start_stays_like_that() {
    for fields in ["disable-model-invocation: maybe", "metadata:\n  opencode/autoinvoke: false"] {
        let file = format!("---\ndescription: x\n{fields}\n---\n\nx\n");

        let export = OpenCode
            .export(Scope::Project, &[existing(".opencode/skills/a/SKILL.md", &file)])
            .unwrap();

        assert_eq!((export.blocks.len(), export.left.len()), (0, 1), "{fields}");
    }
}

/// OpenCode reads all of them, and the one in its own folder counts more.
#[test]
fn several_configurations_are_one() {
    let rule = |effect: &str| {
        format!(r#"[{{ "action": "shell", "resource": "x *", "effect": "{effect}" }}]"#)
    };

    let one = |path: &str, model: &str, effect: &str| {
        let server = format!(r#"{{ "s": {{ "type": "local", "command": ["{model}"] }} }}"#);

        existing(
            path,
            &format!(
                r#"{{ "model": "a/{model}", "permissions": {}, "mcp": {{ "servers": {server} }} }}"#,
                rule(effect)
            ),
        )
    };

    let files = [
        one(".opencode/opencode.jsonc", "last", "deny"),
        one("opencode.json", "first", "allow"),
        one(".opencode/opencode.json", "second", "ask"),
    ];

    let export = OpenCode.export(Scope::Project, &files).unwrap();
    let [block] = export.blocks.as_slice() else { panic!("{:?}", export.blocks) };

    assert_eq!(block.field("model").unwrap().value.as_text(), Some("a/last"));
    assert_eq!(block.listed("mcp").next().unwrap().words("run").collect::<Vec<_>>(), ["last"]);

    assert_eq!(
        rules(std::slice::from_ref(block)),
        ["allow shell x *", "ask shell x *", "deny shell x *"]
    );

    assert_eq!(export.left, []);
}

/// The folders of OpenCode at home hold keys and conversations, too, and nothing of them is looked at.
#[test]
fn nothing_beside_the_setup_is_read() {
    let target = description();

    for path in [
        ".local/share/opencode/auth.json",
        ".local/share/opencode/opencode.db",
        ".config/opencode/node_modules/a/index.js",
        ".config/opencode/cli.json",
    ] {
        for scope in [Scope::Project, Scope::Home] {
            let is_read =
                |place: &keela_target::Location| place.scope == scope && place.holds(path);

            assert!(!target.owns(scope, path) && !target.reads.iter().any(is_read), "{path}");
        }
    }
}
