//! What the plugin answers for each fixture, and what it refuses.
//!
//! The fixtures are examples from the documentation of Krabb. Each says from which page it is.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Existing, Export, Output, PROTOCOL, Scope, Target, Value as Val, hide,
    samples, serve, values,
};

use serde_json::{Value, json};

use crate::Krabb;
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
        ("broken", Scope::Project),
        ("family", Scope::Project),
        ("itself", Scope::Project),
        ("machine", Scope::Home),
        ("newer", Scope::Home),
        ("reference", Scope::Home),
        ("schema", Scope::Home),
        ("strangers", Scope::Home),
    ] {
        let export = Krabb.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let outputs = Krabb.write(scope, &blocks).unwrap();
        let stored: Vec<Output> = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(outputs, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for scope in [Scope::Project, Scope::Home] {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = Krabb.write(scope, &whole).unwrap();

        assert!(outputs.iter().all(|output| output.path() == "Krabbfile"));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();

    let mut answer = Vec::new();

    serve(&Krabb, question.as_slice(), &mut answer).unwrap();

    let answered: Answered = serde_json::from_slice(&answer).unwrap();

    assert_eq!(answered.answer, Answer::Description(description()));
}

/// Krabb keeps keys, conversations, and its own configuration in its home.
#[test]
fn the_home_of_krabb_is_never_read_or_written() {
    let target = description();

    for path in [".krabb/config.toml", ".krabb/plugins.lock", ".krabb/secrets.json"] {
        for scope in [Scope::Project, Scope::Home] {
            assert!(!target.owns(scope, path), "{path}");
            assert!(!target.reads.iter().any(|place| place.holds(path)), "{path}");
        }
    }

    // The old name is only read.

    assert!(!target.owns(Scope::Project, "Krabfile"));
}

fn setup(fields: Value) -> Block {
    serde_json::from_value(json!({ "kind": "setup", "name": "team", "fields": fields })).unwrap()
}

fn agent(name: &str, fields: Value) -> Block {
    serde_json::from_value(json!({ "kind": "agent", "name": name, "fields": fields })).unwrap()
}

fn text(name: &str, value: &str) -> Value {
    json!({ "name": name, "value": { "text": value } })
}

fn list(name: &str, items: &[&str]) -> Value {
    let items: Vec<_> = items.iter().map(|item| json!({ "text": item })).collect();

    json!({ "name": name, "value": { "list": items } })
}

fn own(fields: Value) -> Value {
    json!({ "name": NAME, "value": { "block": { "kind": NAME, "name": "", "fields": fields } } })
}

fn refused(scope: Scope, fields: Value) -> String {
    Krabb.write(scope, &[setup(json!([own(fields)]))]).unwrap_err()
}

/// The entries of the file, as `key = value`.
fn written(scope: Scope, blocks: &[Block]) -> Vec<String> {
    let outputs = Krabb.write(scope, blocks).unwrap();

    let line = |output: &Output| match output {
        Output::Entry { key, value, .. } => format!("{} = {}", key.join("."), shown(value)),
        Output::Item { key, value, .. } => format!("{} + {}", key.join("."), shown(value)),
        other => panic!("{other:?}"),
    };

    outputs.iter().map(line).collect()
}

fn shown(value: &Val) -> String {
    match value {
        Val::Text(text) => text.clone(),
        Val::Bool(yes) => yes.to_string(),
        Val::Int(number) => number.to_string(),
        Val::List(items) => format!("[{}]", items.iter().map(shown).collect::<Vec<_>>().join(", ")),

        Val::Map(entries) => {
            let entries = entries.iter().map(|(name, value)| format!("{name}: {}", shown(value)));

            format!("{{{}}}", entries.collect::<Vec<_>>().join(", "))
        }

        other => panic!("{other:?}"),
    }
}

/// Krabb refuses a file without one of the three.
#[test]
fn a_file_has_a_version_a_configuration_and_a_list_of_plugins() {
    let channel = setup(json!([own(json!([text("channel", "discord")]))]));

    assert_eq!(
        written(Scope::Project, &[channel]),
        ["version = 0.1", "config.channels.discord = {}", "plugins = []"]
    );

    let plugin = setup(json!([own(json!([
        text("plugin", "tools"),
        text("plugin_version", "0.1.0"),
        text("plugin_source", "tools"),
        list("plugin_capabilities", &["tool"]),
    ]))]));

    assert_eq!(
        written(Scope::Project, &[plugin]),
        [
            "version = 0.1",
            "config = {}",
            "plugins + {id: tools, source: index:tools, revision: local, version: 0.1.0, capabilities: [tool]}"
        ]
    );

    assert_eq!(Krabb.write(Scope::Project, &[]).unwrap(), []);
}

#[test]
fn a_setup_is_for_all_of_krabb_or_for_one_place() {
    let settings = |place: Option<Value>| {
        let own_fields: Vec<_> = place
            .into_iter()
            .chain([
                text("provider", "openai"),
                text("tools", "off"),
                text("owner_files", "folder"),
                text("name", "Pinch"),
            ])
            .collect();

        written(Scope::Project, &[setup(json!([text("model", "m"), own(json!(own_fields))]))])
    };

    assert_eq!(
        settings(None),
        [
            "version = 0.1",
            "config.model = m",
            "config.provider = openai",
            "config.tools = false",
            "config.roles.owner.files = folder",
            "config.name = Pinch",
            "plugins = []",
        ]
    );

    // The name is there once, whatever the setup is for.

    assert_eq!(
        settings(Some(text("client", "tui"))),
        [
            "version = 0.1",
            "config.clients.tui.model = m",
            "config.clients.tui.provider = openai",
            "config.clients.tui.tools = false",
            "config.clients.tui.roles.owner.files = folder",
            "config.name = Pinch",
            "plugins = []",
        ]
    );
}

/// Whoever applies the setup of a project chooses for everybody who imports it.
#[test]
fn a_project_cannot_take_the_limits_away() {
    let question = "it would work there without a question to anybody";
    let files = "commands would read the files of a person there";
    let administrator = "commands would run there as the administrator";

    for (name, choice, why) in [
        ("approval", "auto", question),
        ("shell", "on", "commands would run there, on the computer of everybody who imports it"),
        ("preset", "loose", question),
        ("preset", "unrestricted", question),
        ("owner_preset", "loose", question),
        ("member_preset", "unrestricted", question),
        ("admin_visibility", "all", "it shows the private conversations of everybody"),
        ("owner_files", "home", files),
        ("admin_files", "system", files),
        ("owner_elevation", "packages", administrator),
        ("admin_elevation", "services", administrator),
        ("member_elevation", "full", administrator),
    ] {
        let one = setup(json!([own(json!([text(name, choice)]))]));

        assert_eq!(
            Krabb.write(Scope::Project, std::slice::from_ref(&one)).unwrap_err(),
            format!(
                "no project can have `{name} = {choice:?}`, because {why}. Take it out, or apply the setup with \
                 `--home`"
            )
        );

        assert!(Krabb.write(Scope::Home, &[one]).is_ok(), "{name}");
    }
}

/// The version changes with every release, so only a person can say it, and has to know where to look.
#[test]
fn a_plugin_needs_all_that_krabb_compares() {
    let whole = [
        text("plugin", "telegram"),
        text("plugin_version", "0.1.0"),
        text("plugin_source", "https://example.com/telegram"),
        text("plugin_revision", "local"),
        list("plugin_capabilities", &["channel"]),
    ];

    let without = |name: &str| {
        let fields: Vec<_> = whole.iter().filter(|field| field["name"] != name).collect();

        refused(Scope::Home, json!(fields))
    };

    for (name, wanted) in [
        (
            "plugin",
            "`plugin_version` of the setup `team` is about a plugin. Say which one, as in `plugin = \"telegram\"`",
        ),
        (
            "plugin_version",
            "the plugin `telegram` needs `plugin_version`, because Krabb installs nothing else. Where it is \
             installed, `krabb export` writes its version, and `krabb plugin versions telegram` lists all",
        ),
        (
            "plugin_source",
            "the plugin `telegram` needs `plugin_source`, because Krabb installs nothing else. Write \
             `index:telegram` for the official one. Where it is installed, `krabb export` writes its source",
        ),
        (
            "plugin_revision",
            "the plugin `telegram` needs `plugin_revision`, because it is not from the official index. Write its \
             commit, or `local` for a folder",
        ),
        (
            "plugin_capabilities",
            "the plugin `telegram` needs `plugin_capabilities`, because Krabb refuses one that can do something \
             else. Where it is installed, `krabb export` writes them, and `krabb plugin list` shows them",
        ),
    ] {
        assert_eq!(without(name), wanted);
    }
}

fn plugin(source: &str) -> Block {
    setup(json!([own(json!([
        text("plugin", "telegram"),
        text("plugin_version", "0.1.0"),
        text("plugin_source", source),
        text("plugin_revision", "local"),
        list("plugin_capabilities", &["channel"]),
    ]))]))
}

#[test]
fn a_plugin_is_from_where_a_person_can_trust_it() {
    let write = |scope, source: &str| Krabb.write(scope, &[plugin(source)]);

    for source in ["telegram", "index:telegram", "index:telegram@0.1.0"] {
        assert!(write(Scope::Project, source).is_ok(), "{source}");
    }

    let checksum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    for source in [
        "./telegram",
        "krabb-plugins/channels/telegram",
        "https://github.com/a/telegram.git",
        "ssh://git@github.com/a/telegram.git",
        &format!("https://example.com/telegram.tar.gz#sha256={checksum}"),
    ] {
        assert!(write(Scope::Home, source).is_ok(), "{source}");

        assert_eq!(
            write(Scope::Project, source).unwrap_err(),
            format!(
                "no project can have the plugin `telegram` from {source:?}, because it runs with all rights of the \
                 person who imports it. Take it from the official index with `index:telegram`, or apply the setup \
                 with `--home`"
            )
        );
    }

    for source in ["slack", "index:slack", "index:telegram@0.2.0"] {
        assert!(
            write(Scope::Home, source)
                .unwrap_err()
                .contains("is not the plugin `telegram` in its version"),
            "{source}"
        );
    }
}

#[test]
fn the_source_of_a_plugin_has_no_secret() {
    for source in ["https://me:hunter2@example.com/a", "https://hunter2@example.com/a"] {
        for (scope, wanted) in [
            (Scope::Home, "the source of the plugin `telegram` looks like it has a secret in it"),
            (Scope::Project, "no project can have the plugin `telegram` from there"),
        ] {
            let why = Krabb.write(scope, &[plugin(source)]).unwrap_err();

            assert!(why.starts_with(wanted), "{why}");
            assert!(!why.contains("hunter2"), "{why}");
        }
    }
}

/// Everybody who finds a channel can write to it.
#[test]
fn a_channel_that_names_nobody_gets_no_tools() {
    let channel = |more: Vec<Value>| {
        let fields: Vec<_> = [text("channel", "telegram")].into_iter().chain(more).collect();

        setup(json!([own(json!(fields))]))
    };

    for name in ["tools", "shell"] {
        let wanted = format!(
            "the channel `telegram` has `{name}` on and names nobody, so every stranger there could use it. Name \
             people with `owner`, `admin`, or `member`"
        );

        for nobody in [
            vec![],
            vec![text("owner", " ")],
            vec![list("admin", &[])],
            vec![list("allow", &["-1"])],
        ] {
            let one = channel([vec![text(name, "on")], nobody].concat());

            assert_eq!(Krabb.write(Scope::Home, &[one]).unwrap_err(), wanted);
        }

        // Somebody can be named by another setup for the same channel, and not by one for another.
        let open = channel(vec![text(name, "on")]);

        let named = channel(vec![list("member", &["9"])]);

        let other = setup(json!([own(json!([text("channel", "discord"), text("owner", "4")]))]));

        assert!(Krabb.write(Scope::Home, &[open.clone(), named]).is_ok());
        assert_eq!(Krabb.write(Scope::Home, &[open, other]).unwrap_err(), wanted);
    }
}

#[test]
fn what_krabb_would_refuse_is_told_before() {
    for (fields, wanted) in [
        (
            json!([text("channel", "tui")]),
            "`tui` is a client that comes with Krabb, and no channel. Write `client = \"tui\"`",
        ),
        (
            json!([text("channel", "My Chat")]),
            "\"My Chat\" is no ID of a channel. Those have small letters, digits, and `-`",
        ),
        (
            json!([text("plugin", "a_b")]),
            "\"a_b\" is no ID of a plugin. Those have small letters, digits, and `-`",
        ),
        (
            json!([text("owner", "42")]),
            "`owner` of the setup `team` is only for a channel. Say which one, as in `channel = \"telegram\"`",
        ),
        (
            json!([text("channel", "a"), { "name": "theme", "value": { "bool": true } }]),
            "`theme` of the setup `team` is only for a client. Say which one, as in `client = \"tui\"`",
        ),
        (
            json!([{ "name": "worktree", "value": { "bool": true } }]),
            "`worktree` of the setup `team` is only for a channel or a client. Say which one with `channel` or \
             `client`",
        ),
        (
            json!([text("provider", "Open AI")]),
            "`provider` is no ID of a plugin. Those have small letters, digits, and `-`",
        ),
        (json!([text("name", &"a".repeat(65))]), "`name` needs 1 to 64 letters in one line"),
        (
            json!([{ "name": "operation_seconds", "value": { "int": 0 } }]),
            "`operation_seconds` has to be more than 0",
        ),
    ] {
        assert_eq!(refused(Scope::Home, fields), wanted);
    }

    let model = setup(json!([text("model", &"m".repeat(257))]));

    assert_eq!(Krabb.write(Scope::Home, &[model]).unwrap_err(), "`model` needs 1 to 256 letters");
}

#[test]
fn two_setups_cannot_want_one_plugin_in_two_ways() {
    let write = |other| Krabb.write(Scope::Home, &[plugin("index:telegram"), plugin(other)]);

    assert_eq!(write("telegram").unwrap().len(), 3);

    assert_eq!(
        write("index:telegram@0.1.0").unwrap_err(),
        "the setup needs the plugin `telegram` in two different ways. Keep one of them"
    );
}

#[test]
fn an_agent_is_what_krabb_takes() {
    let provider = || own(json!([text("provider", "openai")]));
    let refused = |agent| Krabb.write(Scope::Project, &[agent]).unwrap_err();

    for (one, wanted) in [
        (
            agent("Code_Review", json!([provider()])),
            "Krabb takes no agent with the name `Code_Review`, only small letters, digits, and `-`. Name it as in \
             `const helper = agent \"code-review\" { ... }`",
        ),
        (
            agent("a", json!([text("model", "x")])),
            "the agent `a` needs `provider`, because Krabb refuses an agent without it. Write \
             `krabb { provider = \"openai\" }` with the plugin that its model comes from",
        ),
        (
            agent("a", json!([provider(), text("instructions", &"é".repeat(2049))])),
            "the agent `a` cannot be written: `instructions` has 4098 bytes, and Krabb takes 4096. Make it shorter",
        ),
        (
            agent("a", json!([provider(), text("instructions", "a\tb")])),
            "the agent `a` cannot be written: `instructions` has a tab or another letter that nobody sees, and \
             Krabb takes only the ends of lines",
        ),
    ] {
        assert_eq!(refused(one), wanted);
    }

    let most = "a".repeat(4096);
    let one = agent("a-1", json!([provider(), text("instructions", &most)]));

    assert_eq!(
        written(Scope::Project, &[one])[1],
        format!("config.agents.a-1 = {{provider: openai, instructions: {most}}}")
    );
}

fn existing(path: &str, text: &str) -> Existing {
    Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false }
}

fn export(scope: Scope, config: &str) -> Export {
    let text = format!("version = \"0.1\"\nplugins = []\n[config]\n{config}\n");
    let export = Krabb.export(scope, &[existing("Krabbfile", &text)]).unwrap();

    assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

    export
}

fn told(export: Export) -> Vec<String> {
    export.left.into_iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

fn names(export: &Export) -> Vec<&str> {
    export.blocks.iter().map(|block| block.name.as_str()).collect()
}

/// The value of an option in the block with this name.
fn chosen<'e>(export: &'e Export, block: &str, name: &str) -> Option<&'e Val> {
    let block = export.blocks.iter().find(|one| one.name == block)?;

    values::option(block, NAME, name)
}

/// Later versions of Krabb read the old name only where there is no new one.
#[test]
fn the_new_file_counts_when_both_are_there() {
    let file = |name: &str, provider: &str| {
        existing(
            name,
            &format!("version = \"0.1\"\nplugins = []\nconfig = {{ provider = {provider:?} }}\n"),
        )
    };

    let old = file("Krabfile", "old");
    let new = file("Krabbfile", "new");

    let both = Krabb.export(Scope::Project, &[new, old.clone()]).unwrap();

    assert_eq!(chosen(&both, "project", "provider"), Some(&values::text("new")));
    assert_eq!(both.left.len(), 1);
    assert_eq!(both.left[0].what, "Krabfile");

    let one = Krabb.export(Scope::Project, &[old]).unwrap();

    assert_eq!(chosen(&one, "project", "provider"), Some(&values::text("old")));
    assert_eq!(one.left, []);
}

#[test]
fn a_file_that_krabb_refuses_is_left_as_a_whole() {
    for (text, wanted) in [
        ("[config]\nplugins = []\n", "it has no `version`, so Krabb refuses it"),
        (
            "version = \"0.2\"\nplugins = []\nconfig = {}\n",
            "its `version` is not \"0.1\", which is all that Krabb 0.1.4 reads",
        ),
        (
            "version = \"0.1\"\nplugins = []\n",
            "Krabb refuses it without the table `config` and the list `plugins`",
        ),
        (
            "version = \"0.1\"\n[config]\nname = \"a\"\n",
            "Krabb refuses it without the table `config` and the list `plugins`",
        ),
    ] {
        let export = Krabb.export(Scope::Home, &[existing("Krabbfile", text)]).unwrap();

        assert_eq!(export.blocks, []);
        assert_eq!(told(export), [format!("Krabbfile: {wanted}")]);
    }
}

/// What a channel or a client loses could be what holds it back.
#[test]
fn a_place_stays_behind_as_a_whole_with_a_limit_that_no_setup_can_say() {
    let whole = "it stays behind as a whole, because";

    for (scope, section, wanted) in [
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nquiet = true",
            format!("{whole} a setup has nothing for its `quiet`, which can hold it back"),
        ),
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nadmin = \"7\"",
            format!("{whole} of its `admin`: a setup has no value like this one for it"),
        ),
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nroles.member = { preset = \"chat\" }",
            format!("{whole} of its `roles.member.preset`: a setup has no value like this one for it"),
        ),
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nroles.boss = \"standard\"",
            format!("{whole} a setup has nothing for its `roles.boss`, which can hold it back"),
        ),
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nmodel = 1",
            format!("{whole} of its `model`: it is no text"),
        ),
        (
            Scope::Home,
            "channels.telegram]\nowner = \"1\"\nprovider = \"\"",
            format!(
                "{whole} of its `provider`: `provider` is no ID of a plugin. Those have small letters, digits, and `-`"
            ),
        ),
        (
            Scope::Project,
            "clients.tui]\nshell = true",
            format!(
                "{whole} of its `shell`: no setup for a project can have \"on\" there, because commands would run \
                 there, on the computer of everybody who imports it"
            ),
        ),
        (
            Scope::Home,
            "channels.telegram]\ntools = true",
            "the channel `telegram` has `tools` on and names nobody, so every stranger there could use it. Name \
             people with `owner`, `admin`, or `member`"
                .to_owned(),
        ),
        (Scope::Home, "channels]\ntelegram = 1", "it is no table".to_owned()),
    ] {
        let export = export(scope, &format!("[config.{section}"));

        let place = if section.starts_with("clients") { "clients.tui" } else { "channels.telegram" };

        assert_eq!(export.blocks, [], "{section}");
        assert_eq!(told(export)[0], format!("Krabbfile, `config.{place}`: {wanted}"));
    }
}

/// Without its section, a plugin for a channel would answer everybody.
#[test]
fn the_plugin_of_a_place_that_stays_behind_does_too() {
    let plugin = |id: &str| {
        format!(
            "[[plugins]]\nid = {id:?}\nsource = \"index:{id}\"\nrevision = \"\"\nversion = \"0.1.0\"\n\
             capabilities = [\"channel\"]\n"
        )
    };

    let file = |section: &str| {
        let plugins = plugin("telegram") + &plugin("slack");
        let text = format!("version = \"0.1\"\n{plugins}[config.channels.telegram]\n{section}\n");

        Krabb.export(Scope::Project, &[existing("Krabbfile", &text)]).unwrap()
    };

    let lost = file("quiet = true");

    assert_eq!(names(&lost), ["slack"]);

    assert_eq!(
        told(lost)[1],
        "Krabbfile, `plugins, telegram`: what it is for stays behind, and without those limits it could do more"
    );

    let kept = file("owner = \"42\"");

    assert_eq!(names(&kept), ["telegram", "slack"]);
    assert_eq!(chosen(&kept, "telegram", "owner"), Some(&values::text("42")));
    assert_eq!(chosen(&kept, "telegram", "plugin_source"), Some(&values::text("index:telegram")));
}

#[test]
fn a_plugin_that_no_setup_can_have_is_left() {
    let of = |scope, plugins: &str| {
        let text = format!("version = \"0.1\"\nplugins = [{plugins}]\nconfig = {{}}\n");

        Krabb.export(scope, &[existing("Krabbfile", &text)]).unwrap()
    };

    let one = |source: &str| {
        format!(
            "{{ id = \"a\", source = {source:?}, revision = \"\", version = \"1\", capabilities = [\"tool\"] }}"
        )
    };

    assert!(told(of(Scope::Home, "{ id = \"a\" }"))[0].starts_with(
        "Krabbfile, `plugins, number 1`: Krabb needs the texts `id`, `source`, `revision`, and `version`"
    ));

    assert!(
        told(of(Scope::Project, &one("https://x.com/a")))[0]
            .starts_with("Krabbfile, `plugins, number 1`: no project can have the plugin `a` from")
    );

    assert_eq!(
        told(of(Scope::Home, &[one("index:a"), one("index:a")].join(", "))),
        [
            "Krabbfile, `plugins, number 2`: there is another one with this ID, so Krabb refuses both"
        ]
    );

    // A folder with a plain name must not become a plugin of the index.
    let folder = of(Scope::Home, &one("a"));

    assert_eq!(chosen(&folder, "a", "plugin_source"), Some(&values::text("./a")));
    assert_eq!(chosen(&folder, "a", "plugin_revision"), Some(&values::text("local")));
}

/// A setting that matters has a reason of its own, so that no number of others hides it.
#[test]
fn a_setting_that_matters_says_why() {
    let many: String = (0..200).map(|number| format!("a{number} = 1\n")).collect();

    for (setting, key, why) in [
        ("rules = [{ tool = \"shell_run\" }]", "rules", "they let commands run without a question"),
        (
            "visibility = [{ from = \"a\" }]",
            "visibility",
            "it shows the conversations of one place",
        ),
        ("shares = [\"*\"]", "shares", "it lets plugins share secrets"),
        ("secrets.shared = [\"*\"]", "secrets", "it lets plugins share secrets"),
        ("plugins.memory.primary = \"a\"", "plugins", "it says which plugin does what"),
        ("hatch = \"guest\"", "hatch", "it says who can change the personality"),
        ("personality.role = \"guest\"", "personality", "it says who can change the personality"),
        ("roles.guest = \"loose\"", "roles.guest", "it says what strangers can do"),
        ("clients.partner.token = \"x\"", "clients.partner", "another agent comes in there"),
        ("update = \"off\"", "update", "it has another name in the next Krabb"),
        ("updates = \"off\"", "updates", "it has another name in the next Krabb"),
        ("updates.plugins = \"off\"", "updates.plugins", "it is from a Krabb after 0.1.4"),
        ("scheduler.missed = \"skip\"", "scheduler", "it has another name in the next Krabb"),
        ("timezone = \"UTC\"", "timezone", "it is from a Krabb after 0.1.4"),
        ("schedules.missed = \"skip\"", "schedules", "it is from a Krabb after 0.1.4"),
        ("progress = \"off\"", "progress", "it is from a Krabb after 0.1.4"),
        ("concurrency.workers = 2", "concurrency", "it says how much works at once"),
        ("backups.keep = 0", "backups", "it says how many backups Krabb keeps"),
        ("agents.a.provider = \"x\"\nagents.a.tools = 1", "agents.a", "it has `tools`, which"),
        ("inference.day_tokens = 0", "inference.day_tokens", "`day_tokens` has to be more than 0"),
        ("model = 1", "model", "it is no text"),
        ("channels = 1", "channels", "it is no table"),
    ] {
        let found = told(export(Scope::Home, &format!("{many}{setting}")));

        let wanted = format!("Krabbfile, `config.{key}`: {why}");

        assert!(found[0].starts_with(&wanted), "{setting}: {}", found[0]);

        assert_eq!(
            found.last().unwrap(),
            "Krabbfile, 100 more: a setup has nothing for this setting"
        );
    }
}

/// These say nothing about what a channel can do, so it comes along.
#[test]
fn a_channel_can_lose_what_does_not_hold_it_back() {
    let export = export(
        Scope::Home,
        "[config.channels.telegram]\nowner = \"1\"\nadmin = []\nupdates = \"off\"\nvisibility = []\n\
         roles.guest = \"loose\"\nroles.member = \"standard\"",
    );

    assert_eq!(names(&export), ["telegram"]);
    assert_eq!(chosen(&export, "telegram", "member_preset"), Some(&values::text("standard")));
    assert_eq!(chosen(&export, "telegram", "admin"), None);

    let left: Vec<_> = export.left.iter().map(|left| &*left.what).collect();

    assert_eq!(
        left,
        [
            "Krabbfile, `config.channels.telegram.updates`",
            "Krabbfile, `config.channels.telegram.roles.guest`"
        ]
    );
}

/// One preset anywhere turns on the rules that hold the shell to a folder.
#[test]
fn an_export_says_when_no_preset_comes_along() {
    let alarm = |export: Export| {
        told(export).iter().any(|line| line.starts_with("Krabbfile, `config`: no `preset`"))
    };

    assert!(alarm(export(Scope::Project, "name = \"a\"\npreset = \"loose\"")));

    let kept = "[config.channels.a]\nowner = \"1\"\npreset = \"hardened\"";
    let lost = format!("{kept}\nquiet = true");

    assert!(alarm(export(Scope::Home, &format!("name = \"a\"\n{lost}"))));
    assert!(!alarm(export(Scope::Home, &format!("name = \"a\"\n{kept}"))));
    assert!(!alarm(export(Scope::Home, "name = \"a\"")));
    assert!(!alarm(export(Scope::Home, "name = \"a\"\nroles.owner = \"standard\"")));
}

/// The answer of a plugin has an end, whatever somebody puts into a file.
#[test]
fn a_file_with_very_much_in_it_does_not_stop_an_export() {
    let many = |begin: &str, end: &str| -> String {
        (0..5_000).map(|number| format!("{begin}{number}{end}\n")).collect()
    };

    for config in [
        many("channels.a", ".owner = \"1\""),
        many("agents.a", ".provider = \"x\""),
        many("clients.a", " = {}"),
    ] {
        let export = export(Scope::Home, &config);

        assert!(export.blocks.len() <= 100, "{}", export.blocks.len());
        assert!(export.left.len() <= 102, "{}", export.left.len());
        assert!(serde_json::to_vec(&export).unwrap().len() < 1_000_000);
    }
}

#[test]
fn the_options_of_one_block_stand_together() {
    let mut blocks: Vec<_> = description().options.into_iter().map(|option| option.of).collect();

    blocks.dedup();

    assert_eq!(blocks, ["setup", "agent"]);
}
