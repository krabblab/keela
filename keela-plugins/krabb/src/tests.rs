//! What the plugin answers for each fixture, and what it refuses.
//!
//! The fixtures are examples from the documentation of Krabb. Each says from which page it is.

use std::path::Path;

use keela_host::gather;

use keela_target::{
    Answer, Answered, Block, Command, Existing, Export, Output, PROTOCOL, Proposal, Scope, Target,
    Value as Val, hide, samples, serve, values,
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
        ("family", Scope::Home),
        ("itself", Scope::Project),
        ("machine", Scope::Home),
        ("newer", Scope::Home),
        ("reference", Scope::Home),
        ("schema", Scope::Home),
        ("strangers", Scope::Project),
    ] {
        let export = Krabb.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = Krabb.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for scope in [Scope::Project, Scope::Home] {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = Krabb.write(scope, &whole).unwrap().outputs;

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

    assert_eq!(answered.answer, Answer::Description(description().into()));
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

/// The settings in the file, as `key = value`.
fn written(scope: Scope, blocks: &[Block]) -> Vec<String> {
    fn look(around: &str, value: &Val, found: &mut Vec<String>) {
        let inside = values::entries(value);

        if inside.is_empty() {
            found.push(format!("{around} = {}", shown(value)));
        }

        for (name, value) in inside {
            look(&format!("{around}.{name}"), value, found);
        }
    }

    let mut found = Vec::new();

    for output in Krabb.write(scope, blocks).unwrap().outputs {
        let Output::Entry { key, value, .. } = output else { panic!("{output:?}") };

        look(&key.join("."), &value, &mut found);
    }

    found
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
            "plugins = [{id: tools, source: index:tools, revision: local, version: 0.1.0, capabilities: [tool]}]"
        ]
    );

    assert_eq!(Krabb.write(Scope::Project, &[]).unwrap().outputs, []);
}

#[test]
fn a_setup_is_for_all_of_krabb_or_for_one_place() {
    let settings = |place: Option<Value>| {
        let own_fields: Vec<_> = place
            .into_iter()
            .chain([
                text("provider", "openai"),
                text("approval", "off"),
                text("owner_files", "folder"),
                text("name", "Pinch"),
            ])
            .collect();

        written(Scope::Home, &[setup(json!([text("model", "m"), own(json!(own_fields))]))])
    };

    assert_eq!(
        settings(None),
        [
            "version = 0.1",
            "config.model = m",
            "config.provider = openai",
            "config.approval = off",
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
            "config.clients.tui.approval = off",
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
        ("preset", "loose", question),
        ("preset", "unrestricted", question),
        ("owner_preset", "loose", question),
        ("member_preset", "unrestricted", question),
        ("admin_visibility", "all", "it shows the conversations of others there"),
        ("member_visibility", "integration", "it shows the conversations of others there"),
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

fn chat(platform: &str, people: &[&str]) -> Value {
    let channel = json!({ "kind": "channel", "name": "family", "fields": [
        text("platform", platform),
        list("people", people),
    ] });

    json!({ "name": "channels", "value": { "list": [{ "block": channel }] } })
}

#[test]
fn the_people_of_a_channel_are_members_there() {
    let shell = own(json!([text("channel", "telegram"), text("shell", "off")]));

    assert_eq!(
        written(Scope::Home, &[setup(json!([chat("telegram", &["1", "2"]), shell]))]),
        [
            "version = 0.1",
            "config.channels.telegram.shell = false",
            "config.channels.telegram.member = [1, 2]",
            "plugins = []",
        ]
    );
}

/// Nobody can hand the Krabb of somebody else to people, and no list wins in silence.
#[test]
fn the_people_of_a_channel_are_said_once_and_only_at_home() {
    let family = setup(json!([chat("telegram", &["1"])]));
    let refused = Krabb.write(Scope::Project, std::slice::from_ref(&family)).unwrap_err();

    assert!(refused.contains("Use it with `--home`"), "{refused}");

    let other = setup(json!([own(json!([text("channel", "telegram"), list("member", &["9"])]))]));

    assert!(Krabb.write(Scope::Home, &[family, other]).is_err());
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

        for nobody in [vec![], vec![list("admin", &[])], vec![list("allow", &["-1"])]] {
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

    assert_eq!(write("telegram").unwrap().outputs.len(), 3);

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
        written(Scope::Project, &[one])[2],
        format!("config.agents.a-1.instructions = {most}")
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

    let kept = file("mention = \"@krabb\"");

    assert_eq!(names(&kept), ["telegram", "slack"]);
    assert_eq!(chosen(&kept, "telegram", "mention"), Some(&values::text("@krabb")));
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
        ("tools = true", "tools", "Krabb does nothing with it here"),
        ("shell = true", "shell", "it only counts for clients"),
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

/// Once there is a preset, Krabb takes commands for on wherever nobody says anything.
#[test]
fn a_project_with_a_preset_turns_commands_off_everywhere() {
    let place = |name: &str, id: &str, role: Option<Value>| {
        let fields: Vec<_> = [text(name, id)].into_iter().chain(role).collect();

        setup(json!([own(json!(fields))]))
    };

    let new = setup(json!([own(json!([
        text("plugin", "matrix"),
        text("plugin_version", "0.1.0"),
        text("plugin_source", "index:matrix"),
        list("plugin_capabilities", &["channel"]),
    ]))]));

    let everywhere = [
        "channels.discord",
        "channels.irc",
        "channels.matrix",
        "channels.signal",
        "channels.slack",
        "channels.telegram",
        "channels.whatsapp",
        "clients.cli",
        "clients.tui",
    ]
    .map(|place| format!("config.{place}.shell = false"));

    let off = |scope, role: Option<Value>, around: &str| {
        let blocks =
            [place(around, if around == "channel" { "irc" } else { "tui" }, role), new.clone()];
        let blocks = if around == "channel" {
            blocks.to_vec()
        } else {
            [blocks.to_vec(), vec![place("channel", "irc", None)]].concat()
        };

        let mut found = written(scope, &blocks);

        found.retain(|line| line.contains(".shell"));
        found.sort();
        found
    };

    for role in [text("preset", "standard"), text("owner_files", "folder")] {
        for around in ["channel", "client"] {
            assert_eq!(off(Scope::Project, Some(role.clone()), around), everywhere);
            assert_eq!(off(Scope::Home, Some(role.clone()), around), [""; 0]);
        }
    }

    // Without one, nobody has commands until somebody says it.

    assert_eq!(off(Scope::Project, None, "channel"), [""; 0]);
}

/// Krabb does nothing with either of them there, so it has to stand in each place.
#[test]
fn what_is_off_for_all_of_krabb_is_off_in_every_place() {
    for name in ["tools", "shell"] {
        let all = setup(json!([own(json!([text(name, "off")]))]));

        let mut found = written(Scope::Home, std::slice::from_ref(&all));

        found.retain(|line| line.contains(name));

        assert_eq!(found.len(), 8, "{found:?}");
        assert!(found.iter().all(|line| line.ends_with(&format!(".{name} = false"))), "{found:?}");

        // Whoever says it for one place means that one.
        let one = setup(json!([own(json!([text("client", "tui"), text(name, "on")]))]));
        let found = written(Scope::Home, &[all, one]);

        assert!(found.contains(&format!("config.clients.tui.{name} = true")));
        assert!(found.contains(&format!("config.clients.cli.{name} = false")));

        let on = json!([text(name, "on")]);

        assert_eq!(
            refused(Scope::Home, on),
            format!(
                "`{name} = \"on\"` of the setup `team` is for all of Krabb, and Krabb does nothing with it there. \
                 Write it in a setup for each `channel` or `client` that gets it"
            )
        );
    }
}

#[test]
fn an_option_that_krabb_would_ignore_is_refused() {
    assert_eq!(
        refused(Scope::Home, json!([text("client", "tui"), text("member_preset", "hardened")])),
        "`member_preset` of the setup `team` is only for a channel or all of Krabb. Whoever sits at a client is its \
         owner"
    );

    assert_eq!(
        refused(
            Scope::Home,
            json!([text("client", "tui"), text("tools", "off"), text("shell", "on")])
        ),
        "`shell` is on and `tools` is off for `tui`, and Krabb runs no commands without tools. Turn `tools` on \
         there, or take `shell` out"
    );
}

/// The Krabb of whoever imports it would belong to them.
#[test]
fn a_project_names_no_people() {
    for people in [text("owner", "666"), list("admin", &["666"]), list("member", &["666"])] {
        let name = people["name"].as_str().unwrap().to_owned();
        let fields = json!([text("channel", "telegram"), people]);

        assert_eq!(
            refused(Scope::Project, fields.clone()),
            format!(
                "no project can have `{name}`, because whoever imports it would hand their Krabb to the people in \
                 it. Take it out, or apply the setup with `--home`"
            )
        );

        assert!(Krabb.write(Scope::Home, &[setup(json!([own(fields)]))]).is_ok());
    }

    let export = export(Scope::Project, "[config.channels.telegram]\nowner = \"666\"");

    assert_eq!(export.blocks, []);
    assert!(told(export)[0].starts_with("Krabbfile, `config.channels.telegram`"));
}

#[test]
fn a_project_runs_no_commands() {
    assert_eq!(
        refused(Scope::Project, json!([text("client", "tui"), text("shell", "on")])),
        "no project can have `shell = \"on\"`, because commands would run there, on the computer of everybody who \
         imports it. Take it out, or apply the setup with `--home`"
    );
}

/// Krabb gives a message without a sender the empty ID.
#[test]
fn nobody_is_named_by_an_empty_id() {
    for (field, name) in [
        (text("owner", ""), "owner"),
        (text("owner", " 42"), "owner"),
        (text("mention", " "), "mention"),
        (list("admin", &["7", ""]), "admin"),
        (list("member", &[""]), "member"),
        (list("allow", &["\t"]), "allow"),
    ] {
        let why =
            refused(Scope::Home, json!([text("channel", "telegram"), text("tools", "on"), field]));

        assert!(
            why.starts_with(&format!("`{name}` ")) && why.contains("empty or has a space"),
            "{why}"
        );
    }

    let export = export(Scope::Home, "[config.channels.telegram]\ntools = true\nmember = [\"\"]");

    assert_eq!(export.blocks, []);
}

/// Krabb would refuse the file, or make an address out of it that leads elsewhere.
#[test]
fn a_plugin_has_a_version_a_commit_and_a_checksum_and_nothing_else() {
    let with = |name: &str, value: &str| {
        let mut fields = vec![
            text("plugin", "telegram"),
            text("plugin_version", "0.1.0"),
            text("plugin_source", "https://example.com/a.tar.gz"),
            text("plugin_revision", "local"),
            list("plugin_capabilities", &["channel"]),
        ];

        fields
            .iter_mut()
            .filter(|field| field["name"] == name)
            .for_each(|field| *field = text(name, value));

        Krabb.write(Scope::Home, &[setup(json!([own(json!(fields))]))])
    };

    for version in ["0.1.0", "1.2.3-rc.1+build.5"] {
        assert!(with("plugin_version", version).is_ok(), "{version}");
    }

    for version in ["../../x", "0.1.0@x", "0.1.0/..", "-1", "1..2", "1 2"] {
        assert_eq!(
            with("plugin_version", version).unwrap_err(),
            "`plugin_version` of the plugin `telegram` is no version. Write one as in \"0.1.0\", without anything else"
        );
    }

    for commit in ["0123abc", "release/v1.2"] {
        assert!(with("plugin_revision", commit).is_ok(), "{commit}");
    }

    for commit in ["--upload-pack=x", "a b", "a..b"] {
        assert_eq!(
            with("plugin_revision", commit).unwrap_err(),
            "`plugin_revision` of the plugin `telegram` is no commit, branch, or tag. Write its commit, or `local` \
             for a folder"
        );
    }

    let secret = format!("sha256={}&token=hunter2", "a".repeat(64));

    // Whatever else is wrong with it, no message shows what stands there.
    for source in ["https://example.com/a", "index:telegram", "index:slack", "telegram"] {
        for behind in ["hunter2", "sha256=hunter2", &secret, ""] {
            assert_eq!(
                with("plugin_source", &format!("{source}#{behind}")).unwrap_err(),
                "the source of the plugin `telegram` has something behind `#` that is no checksum. Krabb takes \
                 `#sha256=` and 64 digits there, and nothing else"
            );
        }
    }
}

#[test]
fn a_number_or_a_model_that_krabb_refuses_is_told_before() {
    let int = |name: &str, value: i64| json!({ "name": name, "value": { "int": value } });

    let huge = i64::MAX;

    for (fields, wanted) in [
        (json!([int("max_seconds", 86_401)]), "`max_seconds` is at most 86400"),
        (json!([int("queue_seconds", 301)]), "`queue_seconds` is at most 300"),
        (
            json!([int("task_ceiling_seconds", huge)]),
            "`task_ceiling_seconds` is more seconds than Krabb can count",
        ),
        (
            json!([int("operation_seconds", huge)]),
            "`operation_seconds` is more seconds than Krabb can count",
        ),
        (
            json!([int("task_seconds", 86_401)]),
            "`task_seconds` is 86401, and Krabb refuses more than `task_ceiling_seconds`, which is 86400. Raise that \
             one, or make the other smaller",
        ),
        (
            json!([int("task_seconds", 61), int("task_ceiling_seconds", 60)]),
            "`task_seconds` is 61, and Krabb refuses more than `task_ceiling_seconds`, which is 60. Raise that one, \
             or make the other smaller",
        ),
    ] {
        assert_eq!(refused(Scope::Home, fields), wanted);
    }

    let most = json!([
        int("max_seconds", 86_400),
        int("queue_seconds", 300),
        int("task_seconds", 90_000),
        int("task_ceiling_seconds", 90_000),
        int("day_tokens", huge),
    ]);

    assert!(Krabb.write(Scope::Home, &[setup(json!([own(most)]))]).is_ok());

    for model in ["a\tb", "a\nb"] {
        assert_eq!(
            Krabb.write(Scope::Home, &[setup(json!([text("model", model)]))]).unwrap_err(),
            "`model` needs a name in one line, without a tab"
        );
    }

    let export = export(Scope::Home, "name = \"a\"\ninference.task_seconds = 90000");

    assert_eq!(export.blocks, []);
}

#[test]
fn krabb_takes_64_agents() {
    let agents = |count: usize| {
        let one =
            |number| agent(&format!("a{number}"), json!([own(json!([text("provider", "x")]))]));

        Krabb.write(Scope::Home, &(0..count).map(one).collect::<Vec<_>>())
    };

    assert!(agents(64).is_ok());

    assert_eq!(
        agents(65).unwrap_err(),
        "the setup has 65 agents, and Krabb takes 64. Take some out"
    );
}

/// An import takes everything in the file, so nothing of somebody else can stay beside a setup.
#[test]
fn the_whole_file_belongs_to_the_setup() {
    let outputs = Krabb.write(Scope::Project, &[setup(json!([own(json!([text("name", "a")]))]))]);

    let keys: Vec<_> = outputs
        .unwrap()
        .outputs
        .into_iter()
        .map(|output| match output {
            Output::Entry { key, .. } => key.join("."),
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(keys, ["version", "config", "plugins"]);
}

/// A setup for a project says it by itself, so an export has it only where it says more.
#[test]
fn commands_that_are_off_come_back_the_same() {
    let plugin = |id: &str| {
        format!(
            "[[plugins]]\nid = {id:?}\nsource = \"index:{id}\"\nrevision = \"local\"\nversion = \"0.1.0\"\n\
             capabilities = [\"channel\"]\n"
        )
    };

    let text = format!(
        "version = \"0.1\"\n{}{}[config]\npreset = \"standard\"\n[config.channels.slack]\nshell = false\n\
         [config.channels.irc]\nmention = \"@k\"\n",
        plugin("matrix"),
        plugin("telegram")
    );

    let export = Krabb.export(Scope::Project, &[existing("Krabbfile", &text)]).unwrap();

    assert_eq!(names(&export), ["project", "irc", "matrix", "telegram"]);
    assert_eq!(export.left, []);

    for name in ["irc", "matrix", "telegram"] {
        assert_eq!(chosen(&export, name, "shell"), Some(&values::text("off")), "{name}");
        assert_eq!(chosen(&export, name, "channel"), Some(&values::text(name)));
    }
}

/// Whoever copies the import has not read yet what `--force` takes away, and each command names the file.
#[test]
fn the_import_is_left_to_a_person() {
    let model = json!({ "name": "model", "value": { "text": "gpt-5.5" } });

    for scope in [Scope::Project, Scope::Home] {
        let proposal = Krabb.write(scope, &[setup(json!([model]))]).unwrap();
        let lines: Vec<_> = proposal.commands.iter().map(Command::line).collect();

        assert_eq!(
            lines,
            [
                "krabb validate --path Krabbfile",
                "krabb import --path Krabbfile",
                "krabb service restart"
            ]
        );

        assert!(proposal.commands[1].why.contains("make a backup before"));
        assert_eq!(description().mistakes_in_commands(&proposal), Vec::<String>::new());
        assert_eq!(Krabb.write(scope, &[]).unwrap(), Proposal::default());
    }
}
