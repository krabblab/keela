//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::values::{block, field, list, part, text};

use keela_target::{
    Block, Existing, Export, Field, Output, Part, Proposal, Scope, Target, Value, hide, samples,
};

use serde_json::{Value as Json, json};

use crate::OpenClaw;
use crate::describe::{NAME, description};
use crate::places;

fn folder(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name)
}

fn stored(name: &str, file: &str) -> String {
    std::fs::read_to_string(folder(name).join(file)).unwrap()
}

#[test]
fn every_fixture_gives_its_stored_answers() {
    for name in ["person", "minimal", "broken"] {
        let files = gather(&folder(name).join("home"), &description(), Scope::Home).unwrap().files;
        let export = OpenClaw.export(Scope::Home, &files).unwrap();
        let wanted: Export = serde_json::from_str(&stored(name, "export.json")).unwrap();

        assert_eq!(export, wanted, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = OpenClaw.write(Scope::Home, &blocks).unwrap();
        let wanted: Proposal = serde_json::from_str(&stored(name, "write.json")).unwrap();

        assert_eq!(proposal, wanted, "{name}");
    }
}

#[test]
fn everything_together_is_written_for_a_person_and_for_no_project() {
    let [_, whole] = samples(&description());
    let proposal = OpenClaw.write(Scope::Home, &whole).unwrap();

    assert_eq!(description().mistakes_in(Scope::Home, &proposal.outputs), Vec::<String>::new());
    assert_eq!(description().mistakes_in_commands(&proposal), Vec::<String>::new());

    // Keela asks nothing for a project, because there is no place for it.

    assert!(description().places.iter().all(|place| place.scope == Scope::Home));
}

/// A channel with a token, and with some more fields.
fn channel(platform: &str, more: Vec<Field>) -> Block {
    let token = Value::Secret(vec![Part::Secret("BOT".to_owned())]);
    let token = (platform != "whatsapp").then(|| field("token", token));
    let fields = [field("platform", text(platform))].into_iter().chain(token).chain(more);

    block("channel", "family", fields.collect())
}

fn ids(name: &str, all: &[&str]) -> Field {
    field(name, list(all.iter().map(|id| (*id).to_owned())))
}

fn setup(name: &str, blocks: Vec<Block>) -> Block {
    let kind = format!("{}s", blocks[0].kind);

    block(
        "setup",
        name,
        vec![field(&kind, Value::List(blocks.into_iter().map(Value::Block).collect()))],
    )
}

/// The value at a place in the settings.
fn entry(proposal: &Proposal, wanted: &[&str]) -> Option<Json> {
    proposal.outputs.iter().find_map(|output| match output {
        Output::Entry { key, value, .. } if key == wanted => Some(plain(value)),
        _ => None,
    })
}

fn plain(value: &Value) -> Json {
    match value {
        Value::Bool(yes) => json!(yes),
        Value::Text(text) => json!(text),
        Value::List(items) => items.iter().map(plain).collect(),
        Value::Map(all) => all.iter().map(|(name, value)| (name.clone(), plain(value))).collect(),
        Value::Secret(_) => json!("a secret"),
        _ => Json::Null,
    }
}

#[test]
fn only_those_who_are_named_get_an_answer() {
    let written = |platform: &str, more: Vec<Field>| {
        let proposal =
            OpenClaw.write(Scope::Home, &[setup("a", vec![channel(platform, more)])]).unwrap();

        entry(&proposal, &["channels", platform]).unwrap()
    };

    assert_eq!(
        written("telegram", vec![ids("people", &["1"])]),
        json!({
            "enabled": true, "botToken": "a secret", "configWrites": false,
            "dmPolicy": "allowlist", "allowFrom": ["1"], "groupPolicy": "disabled",
        })
    );

    assert_eq!(
        written("telegram", vec![ids("groups", &["-2"])]),
        json!({
            "enabled": true, "botToken": "a secret", "configWrites": false,
            "dmPolicy": "disabled", "groupPolicy": "allowlist",
            "groups": { "-2": { "requireMention": true, "groupPolicy": "open" } },
        })
    );

    assert_eq!(
        written("discord", vec![ids("groups", &["2"]), field("mention", Value::Bool(false))]),
        json!({
            "enabled": true, "token": "a secret", "configWrites": false,
            "dmPolicy": "disabled", "groupPolicy": "allowlist",
            "guilds": { "2": { "requireMention": false } },
        })
    );

    assert_eq!(
        written("whatsapp", vec![ids("people", &["+391"]), ids("groups", &["2@g.us"])]),
        json!({
            "enabled": true, "configWrites": false,
            "dmPolicy": "allowlist", "allowFrom": ["+391"], "groupPolicy": "open",
            "groups": { "2@g.us": { "requireMention": true } },
        })
    );
}

#[test]
fn a_channel_that_would_let_in_others_is_refused() {
    let refused = |channel: Block| {
        OpenClaw.write(Scope::Home, &[setup("a", vec![channel])]).unwrap_err().to_string()
    };

    for (platform, field, id) in [
        ("telegram", "people", "accessGroup:all"),
        ("telegram", "people", "*"),
        ("telegram", "people", "@ada"),
        ("telegram", "people", "-100200"),
        ("telegram", "groups", "*"),
        ("discord", "people", "channel:999"),
        ("discord", "groups", "general"),
        ("whatsapp", "people", "1@g.us"),
        ("whatsapp", "groups", "+391"),
        ("whatsapp", "groups", "@g.us"),
    ] {
        let why = refused(channel(platform, vec![ids(field, &[id])]));

        assert!(why.contains("which is no ID of one person or group"), "{platform} {id}: {why}");
    }

    let mut with_token = channel("telegram", vec![ids("people", &["+391"])]);

    with_token.fields[0] = field("platform", text("whatsapp"));

    assert!(refused(with_token).contains("there is none on whatsapp"));

    let mut other = channel("telegram", vec![ids("people", &["2"])]);

    other.name = "work".to_owned();

    let twice = setup("a", vec![channel("telegram", vec![ids("people", &["1"])]), other]);
    let why = OpenClaw.write(Scope::Home, &[twice]).unwrap_err().to_string();

    assert!(why.starts_with("the channels `family` and `work` are both on telegram"), "{why}");
}

/// Somebody whom `commands` names could give a command on Telegram, also when the channel does not let them in.
#[test]
fn only_those_who_are_named_can_give_a_command() {
    let who = |more: Vec<Field>| {
        let proposal =
            OpenClaw.write(Scope::Home, &[setup("a", vec![channel("telegram", more)])]).unwrap();

        entry(&proposal, &["commands", "allowFrom", "telegram"])
    };

    assert_eq!(who(vec![ids("people", &["1", "2"])]), Some(json!(["1", "2"])));
    assert_eq!(who(vec![ids("groups", &["-1"])]), Some(json!([])));

    let left = |commands: Json| {
        let export = exported(&json!({
            "commands": commands,
            "channels": { "telegram": {
                "botToken": "${BOT}", "dmPolicy": "allowlist", "allowFrom": ["1"], "groupPolicy": "disabled"
            } },
        }));

        assert_eq!(export.blocks[0].listed("channels").count(), 1);
        export.left.into_iter().map(|left| left.what).collect::<Vec<_>>()
    };

    assert_eq!(left(json!({ "allowFrom": { "telegram": ["1"] } })), [""; 0]);

    assert_eq!(
        left(
            json!({ "allowFrom": { "*": ["1"], "telegram": ["1", "9"] }, "ownerAllowFrom": ["telegram:9"] })
        ),
        ["allowFrom.*", "allowFrom.telegram", "ownerAllowFrom"]
            .map(|key| format!(".openclaw/openclaw.json, `commands.{key}`"))
    );
}

#[test]
fn several_people_do_not_share_one_conversation_by_chance() {
    let scope = |setups: &[Block]| {
        entry(&OpenClaw.write(Scope::Home, setups).unwrap(), &["session", "dmScope"])
    };

    let one = setup("a", vec![channel("telegram", vec![ids("people", &["1"])])]);
    let other = setup("b", vec![channel("discord", vec![ids("people", &["2"])])]);

    assert_eq!(scope(std::slice::from_ref(&one)), None);
    assert_eq!(scope(&[one, other]), Some(json!("per-channel-peer")));

    let mut chosen = setup("a", vec![channel("telegram", vec![ids("people", &["1", "2"])])]);

    chosen.fields.extend(part(NAME, vec![field("dm_scope", text("main"))]));

    assert_eq!(scope(&[chosen]), Some(json!("main")));

    // An export says how it is now, so that nothing changes without a word.
    let export = exported(&json!({ "channels": { "telegram": {
        "botToken": "${BOT}", "dmPolicy": "allowlist", "allowFrom": ["1", "2"], "groupPolicy": "disabled",
    } } }));

    assert_eq!(scope(&export.blocks), Some(json!("main")));
}

fn schedule(name: &str, channel: Option<Block>, more: Vec<Field>) -> Block {
    let mut fields = vec![
        field("cron", text("0 8 * * 1-5")),
        field("instructions", text("Say what is in my calendar; rm -rf /")),
    ];

    fields
        .extend(channel.map(|channel| field("channels", Value::List(vec![Value::Block(channel)]))));
    fields.extend(more);

    block("schedule", name, fields)
}

#[test]
fn a_person_sets_the_time_and_the_words_stay_in_a_file() {
    let line = |schedule: Block| {
        let proposal = OpenClaw.write(Scope::Home, &[setup("a", vec![schedule])]).unwrap();

        assert_eq!(description().mistakes_in_commands(&proposal), Vec::<String>::new());

        let [Output::File { path, text, .. }] = &proposal.outputs[..] else {
            panic!("it is one file");
        };

        assert_eq!(*path, format!("{}morning.md", places::SCHEDULES));
        assert!(text.contains("0 8 * * 1-5"), "a new time is a new file: {text}");
        assert!(text.ends_with("---\n\nSay what is in my calendar; rm -rf /\n"), "{text}");

        proposal.commands[0].line()
    };

    let begin = "openclaw automations add --declaration-key keela:morning --name morning --cron \"0 8 * * 1-5\"";
    let message = "--message \"Do what schedules/morning.md says.\"";

    assert_eq!(line(schedule("morning", None, vec![])), format!("{begin} {message} --no-deliver"));

    for (platform, id, to) in [("telegram", "1", "1"), ("discord", "1", "user:1")] {
        let channel = channel(platform, vec![ids("people", &[id])]);
        let more = vec![field("timezone", text("Europe/Rome")), field("to", text(id))];

        assert_eq!(
            line(schedule("morning", Some(channel), more)),
            format!("{begin} --tz Europe/Rome {message} --announce --channel {platform} --to {to}")
        );
    }
}

#[test]
fn a_schedule_that_no_command_can_have_is_refused() {
    let refused = |schedule: Block| {
        OpenClaw.write(Scope::Home, &[setup("a", vec![schedule])]).unwrap_err().to_string()
    };

    let odd = schedule("morning", None, vec![field("timezone", text("a;b"))]);

    assert!(refused(odd).contains("does not fit into one command"));

    let telegram = channel("telegram", vec![ids("people", &["a;b"])]);
    let nobody = schedule("morning", Some(telegram), vec![field("to", text("a;b"))]);

    assert!(refused(nobody).contains("which is no ID of one person"));

    let many = (0..11).map(|number| schedule(&format!("a{number}"), None, vec![]));
    let why = OpenClaw.write(Scope::Home, &[setup("a", many.collect())]).unwrap_err().to_string();

    assert!(why.starts_with("there are 11 schedules"), "{why}");

    assert!(
        refused(schedule(&"a".repeat(64), None, vec![field("timezone", text("a".repeat(90)))]))
            .contains("shorter name")
    );

    let server = channel("discord", vec![ids("groups", &["2"])]);
    let room = schedule("morning", Some(server), vec![field("to", text("2"))]);

    assert!(refused(room).contains("a whole server there and no room"));
}

#[test]
fn a_schedule_needs_a_tool_that_opens_its_file() {
    let written = |own: Vec<Field>| {
        let mut setup = setup("a", vec![schedule("morning", None, vec![])]);

        setup.fields.extend(part(NAME, own));

        OpenClaw.write(Scope::Home, &[setup]).map(|_| ())
    };

    let profile = |name: &str| field("tools_profile", text(name));

    assert_eq!(written(vec![]), Ok(()));
    assert_eq!(written(vec![profile("coding")]), Ok(()));
    assert_eq!(written(vec![profile("messaging"), ids("more_tools", &["read"])]), Ok(()));

    for bad in [
        vec![profile("messaging")],
        vec![profile("minimal"), ids("more_tools", &["group:web"])],
        vec![ids("denied_tools", &["group:fs"])],
        vec![ids("more_tools", &["read"]), ids("denied_tools", &["read"])],
    ] {
        assert!(written(bad).unwrap_err().to_string().contains("no tool to open its file"));
    }

    // Both are in one file.
    let time = setup("a", vec![schedule("morning", None, vec![])]);

    let tools = block("setup", "b", part(NAME, vec![profile("messaging")]).into_iter().collect());

    assert!(OpenClaw.write(Scope::Home, &[time, tools]).is_err());
}

/// What an export of some settings has, and what it leaves out.
fn exported(settings: &Json) -> Export {
    let file = Existing {
        path: places::SETTINGS.to_owned(),
        text: settings.to_string(),
        is_executable: false,
    };

    OpenClaw.export(Scope::Home, &[file]).unwrap()
}

#[test]
fn an_export_never_lets_in_more_people_than_before() {
    for channel in [
        json!({ "botToken": "${A}" }),
        json!({ "dmPolicy": "pairing", "allowFrom": ["1"] }),
        json!({ "dmPolicy": "open", "allowFrom": ["*"] }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["*"] }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["accessGroup:all"] }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["${ADA}"] }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "groupPolicy": "open" }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "groups": { "*": {} } }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "dm": { "enabled": false } }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "actions": { "sendMessage": false } }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "direct": { "1": { "enabled": false } } }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "accounts": { "b": {} } }),
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1"], "enabled": false }),
    ] {
        let export = exported(&json!({ "channels": { "telegram": channel } }));

        assert_eq!(export.blocks, [], "{channel}");
        assert_eq!(export.left.len(), 1, "{channel}: {:?}", export.left);
    }
}

#[test]
fn what_stands_beside_a_channel_holds_people_back_too() {
    let telegram =
        json!({ "dmPolicy": "allowlist", "allowFrom": ["1", "2"], "groupPolicy": "disabled" });

    for commands in [json!({ "telegram": ["1"] }), json!({ "*": ["1"] }), json!({ "telegram": [] })]
    {
        let export = exported(
            &json!({ "commands": { "allowFrom": commands }, "channels": { "telegram": telegram } }),
        );

        assert_eq!(export.blocks, [], "{commands}");
    }

    let export = exported(&json!({
        "commands": { "allowFrom": { "telegram": ["telegram:1", "user:2"] } },
        "channels": { "telegram": telegram },
    }));

    assert_eq!(export.blocks[0].listed("channels").count(), 1);

    let discord = json!({ "dmPolicy": "disabled", "guilds": { "1": {} } });

    let blocks = |defaults: Json| {
        exported(&json!({ "channels": { "defaults": defaults, "discord": discord } })).blocks
    };

    assert_eq!(blocks(json!({}))[0].listed("channels").count(), 1);
    assert_eq!(blocks(json!({ "groupPolicy": "disabled" })), [], "nobody gets an answer there");
    assert_eq!(blocks(json!({ "contextVisibility": "allowlist" })), []);
}

#[test]
fn a_group_where_only_some_get_an_answer_is_left_out() {
    let export = exported(&json!({ "channels": { "telegram": {
        "botToken": "${BOT}", "dmPolicy": "disabled",
        "groups": {
            "-1": { "groupPolicy": "open", "requireMention": false },
            "-2": { "groupPolicy": "open" },
            "-3": { "allowFrom": ["1"] },
            "-4": { "groupPolicy": "open", "allowFrom": ["1"] },
            "-5": { "groupPolicy": "open", "topics": { "1": { "enabled": false } } },
        },
    } } }));

    let channel = export.blocks[0].listed("channels").next().unwrap();

    assert_eq!(channel.words("groups").collect::<Vec<_>>(), ["-1", "-2"]);
    assert_eq!(channel.field("mention").unwrap().value, Value::Bool(true));

    let left: Vec<_> = export.left.iter().map(|left| left.what.as_str()).collect();

    assert_eq!(left.len(), 4, "{left:?}");

    for group in ["-3", "-4", "-5"] {
        assert!(left.iter().any(|what| what.ends_with(&format!("`groups.{group}`"))), "{left:?}");
    }

    let export = exported(&json!({ "channels": { "whatsapp": {
        "dmPolicy": "allowlist", "allowFrom": ["+391"], "groupPolicy": "allowlist", "groupAllowFrom": ["+391"],
    } } }));

    assert_eq!(
        export.left[0].what,
        ".openclaw/openclaw.json, `channels.whatsapp`, `groupAllowFrom`"
    );
}

#[test]
fn a_server_has_nothing_that_breaks_the_whole_file() {
    for own in [ids("tools", &[]), ids("hidden_tools", &[]), field("timeout", Value::Int(0))] {
        let server = block(
            "mcp",
            "a",
            [ids("run", &["b"])].into_iter().chain(part(NAME, vec![own.clone()])).collect(),
        );

        let why = OpenClaw.write(Scope::Home, &[setup_with(server)]).unwrap_err().to_string();

        assert!(why.contains(&format!("a 0 for `{}`", own.name)), "{why}");
    }
}

fn setup_with(server: Block) -> Block {
    block("setup", "a", vec![field("mcp", Value::List(vec![Value::Block(server)]))])
}

#[test]
fn a_server_that_a_setup_cannot_have_is_left_out() {
    for server in [
        json!({ "url": "https://a.example/mcp" }),
        json!({ "url": "https://a.example/mcp", "transport": "sse" }),
        json!({ "command": "a", "url": "https://a.example/mcp" }),
        json!({ "command": "a", "args": ["${B}"] }),
        json!({ "command": "a", "toolFilter": { "include": "b" } }),
        json!({ "enabled": true }),
    ] {
        let export = exported(&json!({ "mcp": { "servers": { "a": server } } }));

        assert_eq!(export.blocks, [], "{server}");
        assert_eq!(export.left.len(), 1, "{server}: {:?}", export.left);
    }
}

#[test]
fn a_model_needs_its_provider() {
    for model in ["opus", "/opus", "anthropic/"] {
        let setup = block("setup", "a", vec![field("model", text(model))]);

        assert!(
            OpenClaw
                .write(Scope::Home, &[setup])
                .unwrap_err()
                .to_string()
                .contains("needs the provider")
        );
    }
}
