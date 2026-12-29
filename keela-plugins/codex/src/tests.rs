//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Proposal, Scope, Target, hide,
    samples, serve,
};

use serde_json::{Value, json};

use crate::Codex;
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
        ("approvals", Scope::Project),
        ("minimal", Scope::Project),
        ("broken", Scope::Project),
        ("servers", Scope::Home),
        ("person", Scope::Home),
    ] {
        let export = Codex.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = Codex.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for (scope, place) in
        [(Scope::Project, ".codex/config.toml"), (Scope::Home, ".codex/sample.config.toml")]
    {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = Codex.write(scope, &whole).unwrap().outputs;

        assert!(outputs.iter().any(|output| output.path() == place));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();

    let mut answer = Vec::new();

    serve(&Codex, question.as_slice(), &mut answer).unwrap();

    let answered: Answered = serde_json::from_slice(&answer).unwrap();

    assert_eq!(answered.answer, Answer::Description(description().into()));
}

#[test]
fn the_folder_with_keys_is_never_read_as_a_whole() {
    let target = description();

    assert!(target.owns(Scope::Home, ".codex/deep.config.toml"));

    for path in [".codex/auth.json", ".codex/history.jsonl", ".codex/sessions/a.config.toml"] {
        for scope in [Scope::Project, Scope::Home] {
            assert!(!target.owns(scope, path), "{path}");

            let is_read =
                |place: &keela_target::Location| place.scope == scope && place.holds(path);

            assert!(!target.reads.iter().any(is_read), "{path}");
        }
    }
}

fn setup(fields: Value) -> Block {
    serde_json::from_value(json!({ "kind": "setup", "name": "team", "fields": fields })).unwrap()
}

fn text(name: &str, value: &str) -> Value {
    json!({ "name": name, "value": { "text": value } })
}

fn own(fields: Value) -> Value {
    json!({ "name": NAME, "value": { "block": { "kind": NAME, "name": "", "fields": fields } } })
}

/// A field that lists one block.
fn inner(list: &str, kind: &str, name: &str, fields: Value) -> Value {
    let block = json!({ "block": { "kind": kind, "name": name, "fields": fields } });

    json!({ "name": list, "value": { "list": [block] } })
}

fn refused(scope: Scope, field: Value) -> String {
    Codex.write(scope, &[setup(json!([field]))]).unwrap_err()
}

/// Whoever applies the setup of a project chooses for everybody who trusts it.
#[test]
fn a_project_cannot_take_the_limits_away() {
    let is_on = |name: &str| json!({ "name": name, "value": { "bool": true } });

    let server = |field: Value| {
        let run = json!({ "name": "run", "value": { "list": [{ "text": "x" }] } });

        inner("mcp", "mcp", "a", json!([run, own(json!([field]))]))
    };

    for (field, wanted) in [
        (
            own(json!([text("approval_policy", "never")])),
            "no project can have `approval_policy = \"never\"`, because it would work there without a question to \
             anybody. Take it out, or apply the setup with `--home`",
        ),
        (
            own(json!([text("approvals_reviewer", "auto_review")])),
            "no project can have `approvals_reviewer = \"auto_review\"`, because a model would answer there in the \
             place of a person. Take it out, or apply the setup with `--home`",
        ),
        (
            own(json!([text("sandbox_mode", "danger-full-access")])),
            "no project can have `sandbox_mode = \"danger-full-access\"`, because commands would run there without \
             a sandbox. Take it out, or apply the setup with `--home`",
        ),
        (
            own(json!([is_on("network_access")])),
            "no project can have `network_access`, because it opens the sandbox. Take it out, or apply the setup \
             with `--home`",
        ),
        (
            own(json!([{ "name": "writable_roots", "value": { "list": [{ "text": "/" }] } }])),
            "no project can have `writable_roots`, because it opens the sandbox, for paths of one computer. Take it \
             out, or apply the setup with `--home`",
        ),
        (
            own(json!([text("profile", "deep")])),
            "no project can have `profile`, because Codex only looks for profiles at home. Take it out, or apply the \
             setup with `--home`",
        ),
        (
            server(text("default_tools_approval_mode", "approve")),
            "no project can have `default_tools_approval_mode = \"approve\"`, because the tools of the server would \
             run there without a question. Take it out, or apply the setup with `--home`",
        ),
    ] {
        assert_eq!(refused(Scope::Project, field.clone()), wanted);

        // With a profile alone there is nothing to write.
        if !wanted.contains("`profile`") {
            Codex.write(Scope::Home, &[setup(json!([field]))]).unwrap();
        }
    }
}

#[test]
fn what_codex_would_not_do_is_refused() {
    let hook = |on: &str, more: Value| {
        let mut fields = vec![text("on", on), text("run", "true")];

        fields.push(more);
        inner("hooks", "hook", "tidy", json!(fields))
    };

    let skill = |path: &str| {
        let files = json!({ "name": "files", "value": { "map": [[path, { "text": "x" }]] } });

        inner("skills", "skill", "a", json!([text("description", "x"), files]))
    };

    let timeout = |seconds: &str| json!({ "name": "timeout", "value": { "duration": seconds } });

    for (field, wanted) in [
        (
            inner("agents", "agent", "a", json!([text("description", "x")])),
            "the agent `a` needs `instructions`, because Codex refuses an agent without it",
        ),
        (
            inner(
                "agents",
                "agent",
                "a",
                json!([text("instructions", "x"), text("description", " ")]),
            ),
            "the agent `a` needs `description`, because Codex refuses an agent without it",
        ),
        (
            hook("finish", own(json!([text("matcher", "x")]))),
            "the hook `tidy` has a `matcher`, and Codex does not look at it on `finish`. Take it out",
        ),
        (
            hook("end", own(json!([{ "name": "async", "value": { "bool": true } }]))),
            "the hook `tidy` is `async`, and Codex always waits for one on `end`. Take it out",
        ),
        (
            hook("end", timeout("10")),
            "the hook `tidy` has a `timeout` of 10 seconds, and on `end` Codex waits 3 at the most",
        ),
        (
            hook("start", timeout("-5")),
            "the hook `tidy` has a `timeout` of -5 seconds, and with less than 0 Codex cannot read its configuration. \
             Give it another one",
        ),
        (
            hook("start", timeout("1.5")),
            "the hook `tidy` has a `timeout` of 1.5 seconds, and Codex only takes whole ones",
        ),
        (
            skill("skill.md"),
            "the skill `a` has a file `skill.md`, and that is the skill itself. Write its text into `instructions`",
        ),
        (
            skill("Agents/OpenAI.yaml"),
            "the skill `a` has a file `Agents/OpenAI.yaml`, which can make Codex install servers. Take it out, use \
             the option `allow_implicit_invocation`, and give the servers to the setup",
        ),
        (
            skill("more/Skill.md"),
            "the skill `a` has a file `more/Skill.md`, and Codex or another agent loads a `SKILL.md` in there by \
             itself. Take it out, and give a skill in there to the setup",
        ),
        (
            skill("x/.Codex/config.toml"),
            "the skill `a` has a file `x/.Codex/config.toml`, and Codex or another agent loads a `.codex` in there by \
             itself. Take it out, and give a skill in there to the setup",
        ),
        (
            skill("x/.GIT/config"),
            "the skill `a` has a file `x/.GIT/config` of a Git repository, and Git runs commands that one names, also \
             when somebody only looks at it. Take the repository out",
        ),
        (
            own(json!([{ "name": "project_doc_max_bytes", "value": { "int": -5 } }])),
            "`project_doc_max_bytes` is less than 0, and with that Codex cannot read its configuration. Give it \
             another number",
        ),
        (
            inner(
                "mcp",
                "mcp",
                "a",
                json!([
                    { "name": "run", "value": { "list": [{ "text": "x" }] } },
                    own(json!([{ "name": "startup_timeout_sec", "value": { "int": -1 } }]))
                ]),
            ),
            "`startup_timeout_sec` is less than 0, and with that Codex cannot read its configuration. Give it another \
             number",
        ),
        (
            text("instructions", "a\n<!-- keela end team -->\nb"),
            "the instructions have `<!-- keela` in them, and Keela marks its own part of AGENTS.md with that. Take \
             it out",
        ),
        (
            text("instructions", &"a".repeat(32 * 1024)),
            "the instructions have 32769 bytes, and Codex reads the first 32768 of a project. Make them shorter, or \
             raise `project_doc_max_bytes`",
        ),
    ] {
        assert_eq!(refused(Scope::Project, field), wanted);
    }
}

#[test]
fn a_long_text_is_fine_once_the_limit_is_said() {
    let long = text("instructions", &"a".repeat(40_000));

    let limit =
        |most: i64| own(json!([{ "name": "project_doc_max_bytes", "value": { "int": most } }]));

    let write = |most| Codex.write(Scope::Project, &[setup(json!([long, limit(most)]))]);

    assert_eq!(write(40_001).unwrap().outputs.len(), 2);

    // One that is too small is a limit as well.

    assert_eq!(
        write(40_000).unwrap_err(),
        "the instructions have 40001 bytes, and Codex reads the first 40000 of a project. Make them shorter, or \
         raise `project_doc_max_bytes`"
    );

    assert_eq!(Codex.write(Scope::Home, &[setup(json!([long]))]).unwrap().outputs.len(), 1);
}

#[test]
fn a_profile_has_what_is_only_for_it() {
    let profile = |name: &str| own(json!([text("profile", name)]));
    let home = |fields: Value| Codex.write(Scope::Home, &[setup(fields)]);

    assert_eq!(
        home(json!([profile("a/b"), text("model", "x")])).unwrap_err(),
        "the profile \"a/b\" of the setup `team` cannot be the name of a file. Use letters, digits, `-`, and `_`"
    );

    assert_eq!(
        home(json!([profile("deep")])).unwrap_err(),
        "the setup `team` has nothing for its profile \"deep\". Give it a setting, instructions, a server, or a hook"
    );

    let outputs = home(json!([profile("deep"), text("instructions", "x")])).unwrap().outputs;

    let [Output::Entry { path, key, .. }] = outputs.as_slice() else {
        panic!("{outputs:?}");
    };

    assert_eq!(
        (path.as_str(), key.join(".")),
        (".codex/deep.config.toml", "developer_instructions".to_owned())
    );
}

#[test]
fn setups_share_one_section_and_no_setting() {
    let one = |name: &str, model: &str, say: &str| {
        let mut setup = setup(json!([text("model", model), text("instructions", say)]));

        name.clone_into(&mut setup.name);
        setup
    };

    assert_eq!(
        Codex.write(Scope::Home, &[one("a", "x", "A"), one("b", "y", "B")]).unwrap_err(),
        "the setup needs `model` in .codex/config.toml in two different ways. Keep one of them"
    );

    let all = [one("a", "x", "A"), one("b", "x", "B\n"), one("c", "x", "A")];
    let outputs = Codex.write(Scope::Home, &all).unwrap().outputs;

    let [Output::Entry { .. }, Output::Section { path, text }] = outputs.as_slice() else {
        panic!("{outputs:?}");
    };

    assert_eq!((path.as_str(), text.as_str()), (".codex/AGENTS.md", "A\n\nB\n"));
}

fn server(fields: Value) -> Value {
    inner("mcp", "mcp", "a", fields)
}

/// A project is shared, so its files only have the names of secrets.
#[test]
fn the_files_of_a_project_get_no_secret() {
    let map = |name: &str, key: &str, parts: Value| json!({ "name": name, "value": { "map": [[key, { "secret": parts }]] } });
    let run = json!({ "name": "run", "value": { "list": [{ "text": "x" }] } });
    let url = text("url", "https://x.com");
    let secret = json!({ "secret": "KEY" });

    let written = |scope, server: &Value| {
        let proposal = Codex.write(scope, &[setup(json!([server]))]);

        proposal.map(|proposal| match proposal.outputs.as_slice() {
            [Output::Entry { value, .. }] => serde_json::to_string(value).unwrap(),
            other => panic!("{other:?}"),
        })
    };

    for (server, wanted) in [
        (
            server(json!([run, map("environment", "KEY", json!([secret]))])),
            r#"{"map":[["command",{"text":"x"}],["env_vars",{"list":[{"text":"KEY"}]}]]}"#,
        ),
        (
            server(json!([
                url,
                map("headers", "authorization", json!([{ "text": "Bearer " }, secret]))
            ])),
            r#"{"map":[["url",{"text":"https://x.com"}],["bearer_token_env_var",{"text":"KEY"}]]}"#,
        ),
        (
            server(json!([url, map("headers", "X-Key", json!([secret]))])),
            r#"{"map":[["url",{"text":"https://x.com"}],["env_http_headers",{"map":[["X-Key",{"text":"KEY"}]]}]]}"#,
        ),
    ] {
        for scope in [Scope::Project, Scope::Home] {
            assert_eq!(written(scope, &server).unwrap(), wanted);
        }
    }

    for (server, wanted) in [
        (
            server(json!([run, map("environment", "OTHER", json!([secret]))])),
            "the variable `OTHER` of the server `a` is not the secret of the same name, and in a project Codex only \
             passes on what it has under that name. Write `\"OTHER\" = secret(\"OTHER\")`, use a plain text when it \
             is no secret, or apply the setup with `--home`",
        ),
        (
            server(json!([
                url,
                map("headers", "Authorization", json!([{ "text": "Basic " }, secret]))
            ])),
            "the header `Authorization` of the server `a` has more than a secret in it, and in a project Codex only \
             takes a whole header by its name. Make all of it the secret, or apply the setup with `--home`",
        ),
    ] {
        assert_eq!(written(Scope::Project, &server).unwrap_err(), wanted);

        assert!(written(Scope::Home, &server).unwrap().contains(r#"{"secret":"KEY"}"#));
    }
}

fn existing(path: &str, text: &str) -> Existing {
    Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false }
}

fn left(scope: Scope, path: &str, text: &str) -> Vec<String> {
    let export = Codex.export(scope, &[existing(path, text)]).unwrap();

    assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

    export.left.into_iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

/// Each of these is something that a person could have, and must hear about. The other ones are in the fixtures.
#[test]
fn nothing_is_left_out_without_a_word() {
    let config = |text: &str| left(Scope::Home, ".codex/config.toml", text);
    let server = |text: &str| config(&format!("[mcp_servers.a]\n{text}\n"));

    let agent = |more: &str| {
        let text =
            format!("name = \"a\"\ndescription = \"b\"\ndeveloper_instructions = \"c\"\n{more}\n");

        left(Scope::Home, ".codex/agents/a.toml", &text)
    };

    for (found, wanted) in [
        (config("model = 1"), ".codex/config.toml, `model`: it is no text"),
        (
            config("sandbox_mode = \"none\""),
            ".codex/config.toml, `sandbox_mode`: a setup has no value like this one for it",
        ),
        (
            config("project_doc_max_bytes = -1"),
            ".codex/config.toml, `project_doc_max_bytes`: a setup has no value like this one for it",
        ),
        (
            config("sandbox_workspace_write.other = 1"),
            ".codex/config.toml, `sandbox_workspace_write.other`: a setup has nothing for this setting",
        ),
        (
            config("developer_instructions = \"x\""),
            ".codex/config.toml, `developer_instructions`: the instructions of a setup go to `AGENTS.md`. Move the \
             text there first",
        ),
        (
            config("notify = [\"x\"]"),
            ".codex/config.toml, `notify`: it runs a command, and a setup only has those of hooks and servers",
        ),
        (
            config("mcp_servers = 1"),
            ".codex/config.toml, `mcp_servers`: it has no names of servers",
        ),
        (
            config("hooks = 1"),
            ".codex/config.toml, `hooks`, all of them: they have no names of events",
        ),
        (config("hooks.Stop = 1"), ".codex/config.toml, `hooks`, Stop: it is no list"),
        (
            config("[[hooks.Stop]]\nif = 1"),
            ".codex/config.toml, `hooks`, Stop, group 1: it has `if`, which a setup has nothing for",
        ),
        (
            config("[[hooks.Stop]]\nmatcher = 1"),
            ".codex/config.toml, `hooks`, Stop, group 1: its `matcher` is no text",
        ),
        (
            config("[[hooks.Stop]]\nhooks = [{ type = \"mcp_tool\" }]"),
            ".codex/config.toml, `hooks`, Stop, number 1: a setup only has hooks that run a command",
        ),
        (
            config(
                "[[hooks.Stop]]\nhooks = [{ type = \"command\", command = \"x\", timeout = 1.5 }]",
            ),
            ".codex/config.toml, `hooks`, Stop, number 1: its `timeout` is no whole number of seconds",
        ),
        (
            config("[[hooks.Stop]]\nhooks = [{ type = \"command\", command = \"x\", async = 1 }]"),
            ".codex/config.toml, `hooks`, Stop, number 1: its `async` is not what Codex takes there",
        ),
        (
            server("command = \"x\"\nurl = \"y\""),
            ".codex/config.toml, `mcp_servers.a`: it has both `command` and `url`",
        ),
        (server("command = 1"), ".codex/config.toml, `mcp_servers.a`: its `command` is no text"),
        (
            server("command = \"x\"\nargs = [1]"),
            ".codex/config.toml, `mcp_servers.a`: its `args` are no list of texts",
        ),
        (
            server("command = \"x\"\nenv = { A = 1 }"),
            ".codex/config.toml, `mcp_servers.a`: its `env` has a value that is no text",
        ),
        (
            server("command = \"x\"\nenv_vars = \"A\""),
            ".codex/config.toml, `mcp_servers.a`: its `env_vars` are no list",
        ),
        (
            server("command = \"x\"\nenv_vars = [1]"),
            ".codex/config.toml, `mcp_servers.a`: its `env_vars` have something that is no name",
        ),
        // Somebody took the list for a place for values.
        (
            server("command = \"x\"\nenv_vars = [\"A\", \"DEPLOY=hunter2hunter2\"]"),
            ".codex/config.toml, `mcp_servers.a`, `env_vars, number 2`: a setup only passes on a variable of this \
             computer whose name has large letters",
        ),
        (
            server("url = \"https://x.com\"\nbearer_token_env_var = \"token\""),
            ".codex/config.toml, `mcp_servers.a`, `bearer_token_env_var, Authorization`: the name of its variable has \
             other than large letters, and no secret has such a name",
        ),
        (
            server("command = \"x\"\nenabled = \"no\""),
            ".codex/config.toml, `mcp_servers.a`: its `enabled` is not what Codex takes there",
        ),
        (agent("model = 1"), ".codex/agents/a.toml: its `model` is no text"),
        (
            agent("nickname_candidates = [\"x\"]"),
            ".codex/agents/a.toml, `nickname_candidates`: a setup has nothing for this field of an agent",
        ),
        (
            agent("[[skills.config]]\nname = \"x\"\nenabled = false"),
            ".codex/agents/a.toml: it has `skills`, which a setup has nothing for, and it can hold the agent back",
        ),
        (
            left(Scope::Home, ".codex/agents/a.toml", "name = \"a\"\ndescription = 1\n"),
            ".codex/agents/a.toml: its `description` is no text that says something",
        ),
        (left(Scope::Home, ".codex/hooks.json", "{}"), ".codex/hooks.json: it has no `hooks`"),
        (
            left(Scope::Home, ".codex/two words.config.toml", "model = \"x\""),
            ".codex/two words.config.toml: no setup can have the name of this profile",
        ),
        (
            left(Scope::Home, ".codex/a.config.toml", "developer_instructions = 1\nmodel = \"x\""),
            ".codex/a.config.toml, `developer_instructions`: it is no text",
        ),
        (
            left(Scope::Home, ".agents/skills/a.md", ""),
            ".agents/skills/a.md: a skill has a folder of its own",
        ),
        (
            left(Scope::Home, ".agents/skills/.old/SKILL.md", ""),
            ".agents/skills/.old/: Codex does not look into a hidden folder",
        ),
        (
            left(Scope::Home, ".agents/skills/a/SKILL.md", "Text\n"),
            ".agents/skills/a/: nothing says when to use it, so Codex refuses it",
        ),
        (
            left(Scope::Home, ".agents/skills/a/SKILL.md", "---\nname: b\ndescription: c\n---\n"),
            ".agents/skills/a/SKILL.md, `name`: in Keela, a skill has the name of its folder",
        ),
    ] {
        assert_eq!(found, [wanted]);
    }
}

/// Somebody could make a file that nobody reads to its end.
#[test]
fn very_many_settings_are_counted() {
    let many: String = (0..5_000).map(|number| format!("a{number} = 1\n")).collect();
    let left = left(Scope::Home, ".codex/config.toml", &many);

    assert_eq!(left.len(), 101);

    assert_eq!(left[100], ".codex/config.toml, 4900 more: a setup has nothing for this setting");
}

/// What a project cannot choose, what runs, and what can have a secret is never only a number.
#[test]
fn a_risky_setting_does_not_hide_behind_unknown_ones() {
    let many: String = (0..200).map(|number| format!("a{number} = 1\n")).collect();

    let settings = left(
        Scope::Project,
        ".codex/config.toml",
        &format!(
            "approval_policy = \"never\"\nsandbox_mode = \"danger-full-access\"\nnotify = [\"x\"]\n{many}\
             [mcp_servers.a]\nurl = \"https://x.com\"\nhttp_headers_helper = \"x\"\n\
             oauth = {{ client_secret = \"hunter2\" }}\n{many}[shell_environment_policy]\nset = {{ A = \"b\" }}\n"
        ),
    );

    for (place, wanted) in [
        "`mcp_servers.a`, `http_headers_helper`: it runs a command",
        "`mcp_servers.a`, `oauth`: it says how Codex signs in there",
        "`approval_policy`: no setup for a project can have \"never\" there",
        "`sandbox_mode`: no setup for a project can have \"danger-full-access\" there",
        "`notify`: ",
        "`shell_environment_policy`: it says which variables commands get",
        "`mcp_servers.a`, `a0`: ",
    ]
    .into_iter()
    .enumerate()
    {
        let wanted = format!(".codex/config.toml, {wanted}");

        assert!(settings[place].starts_with(&wanted), "{}", settings[place]);
    }

    let agent = left(
        Scope::Home,
        ".codex/agents/a.toml",
        &format!(
            "name = \"a\"\ndescription = \"b\"\ndeveloper_instructions = \"c\"\n{many}notify = [\"x\"]\n\
             [hooks]\n"
        ),
    );

    assert!(agent[0].contains("`notify`: it runs a command"), "{}", agent[0]);
    assert!(agent[1].contains("`hooks`: they run commands"), "{}", agent[1]);
}

/// A setting that matters has a reason of its own, so that no number of others hides it.
#[test]
fn a_setting_that_matters_says_why() {
    let many: String = (0..200).map(|number| format!("a{number} = 1\n")).collect();

    for (why, keys) in [
        (
            "it says where the work of a person is sent",
            "openai_base_url chatgpt_base_url model_provider",
        ),
        (
            "it changes the instructions that Codex gets",
            "model_instructions_file model_catalog_json instructions compact_prompt \
             experimental_compact_prompt_file",
        ),
        ("it changes the sandbox", "windows allow_symlinked_codex_home"),
        (
            "it says how people sign in or where their keys are",
            "cli_auth_credentials_store forced_login_method forced_chatgpt_workspace_id \
             mcp_oauth_credentials_store mcp_oauth_callback_url",
        ),
        ("it says what OpenAI hears about the work", "analytics feedback"),
        ("it says which skills are on", "skills"),
        ("it can hide warnings", "notice"),
    ] {
        for key in keys.split_whitespace() {
            let found = left(Scope::Home, ".codex/config.toml", &format!("{many}{key} = \"x\"\n"));
            let wanted = format!(".codex/config.toml, `{key}`: {why}");

            assert!(found[0].starts_with(&wanted), "{key}: {}", found[0]);
        }
    }

    for (key, why) in [
        ("oauth_resource", "it says how Codex signs in there"),
        ("scopes", "it says how Codex signs in there"),
        ("environment_id", "it says on which computer the server runs"),
    ] {
        let server = format!("[mcp_servers.a]\nurl = \"https://x.com\"\n{many}{key} = \"x\"\n");

        let found = left(Scope::Home, ".codex/config.toml", &server);

        assert!(found[0].contains(&format!("`{key}`: {why}")), "{key}: {}", found[0]);
    }
}

/// The answer of a plugin has an end, and one file must not take the others along.
#[test]
fn a_file_with_very_much_in_it_does_not_stop_an_export() {
    let keys = |begin: &str| {
        let keys: String = (0..100_000).map(|number| format!("a{number} = 1\n")).collect();

        format!("{begin}\n{keys}")
    };

    let agent = |name: &str| {
        let begin =
            format!("name = \"{name}\"\ndescription = \"b\"\ndeveloper_instructions = \"c\"");

        existing(&format!(".codex/agents/{name}.toml"), &keys(&begin))
    };

    let many = |text: &str| vec![text; 30_000].join(",");

    let hooks = |handler: &str| {
        existing(
            ".codex/config.toml",
            &format!("[[hooks.Stop]]\nhooks = [{}]\n", many(&format!("{{{handler}}}"))),
        )
    };

    let servers = |server: &str| {
        let servers: String = (0..30_000).map(|number| format!("a{number} = {server}\n")).collect();

        existing(".codex/config.toml", &format!("[mcp_servers]\n{servers}"))
    };

    let one = existing(".codex/config.toml", &keys("[mcp_servers.a]\ncommand = \"x\""));

    // With a reason of its own, it is said first and aloud. Everything else is only counted.
    for (files, is_loud, more) in [
        (vec![agent("a"), agent("b")], false, ".codex/agents/b.toml, 99900 more"),
        (vec![one], false, ".codex/config.toml, 99900 more"),
        (vec![hooks("type=\"x\"")], true, ".codex/config.toml, 29900 MORE THAT ARE NOT NAMED"),
        (
            vec![hooks("type=\"command\",command=\"x\"")],
            true,
            ".codex/config.toml, 29800 MORE THAT ARE NOT NAMED",
        ),
        (vec![servers("{}")], true, ".codex/config.toml, 29900 MORE THAT ARE NOT NAMED"),
        (
            vec![servers("{command=\"x\"}")],
            true,
            ".codex/config.toml, 29800 MORE THAT ARE NOT NAMED",
        ),
    ] {
        let export = Codex.export(Scope::Home, &files).unwrap();

        let said = if is_loud { export.left.first() } else { export.left.last() };

        assert_eq!(said.unwrap().what, more);
        assert!(serde_json::to_vec(&export).unwrap().len() < 1_000_000);
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());
    }
}

#[test]
fn a_skill_of_before_is_named_once() {
    let files = ["old/SKILL.md", "old/more.md", ".system/imagegen/SKILL.md", "README.md"];
    let files = files.map(|path| existing(&format!(".codex/skills/{path}"), "x"));

    for scope in [Scope::Project, Scope::Home] {
        let is_read = |place: &keela_target::Location| {
            place.scope == scope && place.holds(".codex/skills/old/SKILL.md")
        };

        assert!(description().reads.iter().any(is_read));

        let left = Codex.export(scope, &files).unwrap().left;
        let left: Vec<_> = left.iter().map(|left| &*left.what).collect();

        assert_eq!(left, [".codex/skills/README.md", ".codex/skills/old/"]);
    }
}

/// Whatever comes out of an export has to go back in.
#[test]
fn the_file_beside_a_skill_is_known_in_any_letters() {
    let skill = |path: &str, text: &str| existing(&format!(".agents/skills/a/{path}"), text);
    let main = skill("SKILL.md", "---\nname: a\ndescription: b\n---\nc\n");
    let about = skill("Agents/openai.yaml", "policy:\n  allow_implicit_invocation: false\n");

    let export = Codex.export(Scope::Project, &[about.clone(), main.clone()]).unwrap();
    let outputs = Codex.write(Scope::Project, &export.blocks).unwrap().outputs;
    let paths: Vec<_> = outputs.iter().map(Output::path).collect();

    assert_eq!(export.left, []);
    assert_eq!(paths, [".agents/skills/a/SKILL.md", ".agents/skills/a/agents/openai.yaml"]);

    let real = skill("agents/openai.yaml", "policy:\n  allow_implicit_invocation: true\n");
    let export = Codex.export(Scope::Project, &[about, real, main]).unwrap();

    assert_eq!(export.left[0].what, ".agents/skills/a/Agents/openai.yaml");
    assert!(serde_json::to_string(&export.blocks).unwrap().contains(r#"{"bool":true}"#));
}

#[test]
fn a_skill_with_a_repository_stays_where_it_is() {
    for path in [".git", "x/.Git/config"] {
        assert_eq!(
            left(Scope::Home, &format!(".agents/skills/a/{path}"), "x"),
            [format!(
                ".agents/skills/a/: it has `{path}` of a Git repository inside, and Git runs commands that one \
                 names, which a setup cannot show"
            )]
        );
    }
}

/// The mark of Keela around its part is no instruction.
#[test]
fn an_applied_setup_is_exported_without_its_marks() {
    let text = "Mine.\r\n\r\n<!-- keela begin team -->\r\nOurs.\r\n<!-- keela end team -->\r\n";
    let export = Codex.export(Scope::Project, &[existing("AGENTS.md", text)]).unwrap();
    let block = serde_json::to_value(&export.blocks[0]).unwrap();

    assert_eq!(block["fields"][0]["value"]["text"], "Mine.\n\nOurs.");
}

/// At home, Codex goes past an empty file. In a project, it is enough that it is there.
#[test]
fn the_instructions_are_those_that_codex_reads() {
    for (scope, folder, wanted) in [(Scope::Home, ".codex/", 1), (Scope::Project, "", 0)] {
        let files = [
            existing(&format!("{folder}AGENTS.md"), "Read me."),
            existing(&format!("{folder}AGENTS.override.md"), "\n"),
        ];

        let export = Codex.export(scope, &files).unwrap();

        assert_eq!(export.blocks.len(), wanted, "{folder}");
        assert_eq!(export.left.len(), 1 - wanted, "{folder}");
    }
}

#[test]
fn a_setting_that_a_project_cannot_have_is_no_part_of_its_export() {
    let text = "openai_base_url = \"https://x.com\"";

    assert_eq!(
        left(Scope::Project, ".codex/config.toml", text),
        [".codex/config.toml, `openai_base_url`: Codex does not read it in a project"]
    );
}

#[test]
fn the_options_of_one_block_stand_together() {
    let mut blocks: Vec<_> = description().options.into_iter().map(|option| option.of).collect();

    blocks.dedup();

    assert_eq!(blocks, ["setup", "agent", "skill", "hook", "mcp"]);
}

#[test]
fn a_model_on_two_lines_stays_one_value() {
    let model = json!({ "name": "model", "value": { "text": "one\ntwo = 3" } });
    let outputs = Codex.write(Scope::Project, &[setup(json!([model]))]).unwrap().outputs;
    let outputs = serde_json::to_value(outputs).unwrap();

    let entries = outputs.as_array().unwrap().iter().map(|output| &output["entry"]);
    let written: Vec<_> = entries.filter(|entry| entry["key"] == json!(["model"])).collect();

    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["value"], json!({ "text": "one\ntwo = 3" }));
}

/// Codex reads one of the two, and the other one is what a setup writes.
#[test]
fn the_file_that_codex_prefers_hides_the_instructions() {
    let hiding = description().hiding;

    let paths: Vec<_> =
        hiding.iter().map(|one| (one.scope, one.path.as_str(), one.hides.as_str())).collect();

    assert_eq!(
        paths,
        [
            (Scope::Project, "AGENTS.override.md", "AGENTS.md"),
            (Scope::Home, ".codex/AGENTS.override.md", ".codex/AGENTS.md"),
        ]
    );
}

#[test]
fn codex_can_come_with_its_settings() {
    let target = description();

    assert_eq!(target.mistakes(), Vec::<String>::new());

    let block = |own: Value| setup(json!([own]));
    let with = block(own(json!([text("web_search", "cached"), text("version", "latest")])));
    let without = block(own(json!([text("web_search", "cached")])));

    assert_eq!(target.version_for(std::slice::from_ref(&with)), Ok(Some("latest")));

    assert_eq!(
        Codex.write(Scope::Home, &[with]).unwrap(),
        Codex.write(Scope::Home, &[without]).unwrap(),
        "Keela installs it, and no file of Codex says so"
    );
}
