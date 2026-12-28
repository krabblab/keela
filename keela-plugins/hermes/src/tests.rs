//! What the plugin answers for each fixture, and what it refuses.

use std::collections::BTreeSet;

use std::path::Path;

use keela_host::gather;

use keela_target::values::{block, field, list, part, text};

use keela_target::{
    Block, Existing, Export, Field, Output, Part, Proposal, Scope, Target, Value, hide, samples,
};

use crate::Hermes;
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
        let export = Hermes.export(Scope::Home, &files).unwrap();
        let wanted: Export = serde_json::from_str(&stored(name, "export.json")).unwrap();

        assert_eq!(export, wanted, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = Hermes.write(Scope::Home, &blocks).unwrap();
        let wanted: Proposal = serde_json::from_str(&stored(name, "write.json")).unwrap();

        assert_eq!(proposal, wanted, "{name}");
    }
}

#[test]
fn everything_together_is_written_for_a_person_and_for_no_project() {
    let [_, whole] = samples(&description());
    let proposal = Hermes.write(Scope::Home, &whole).unwrap();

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

fn setup(blocks: Vec<Block>) -> Block {
    let kind = &blocks[0].kind;
    let kind = if kind == "mcp" { kind.clone() } else { format!("{kind}s") };

    block(
        "setup",
        "a",
        vec![field(&kind, Value::List(blocks.into_iter().map(Value::Block).collect()))],
    )
}

fn written(block: Block) -> Result<Proposal, String> {
    let proposal =
        Hermes.write(Scope::Home, &[setup(vec![block])]).map_err(|why| why.to_string())?;

    assert_eq!(description().mistakes_in(Scope::Home, &proposal.outputs), Vec::<String>::new());
    assert_eq!(description().mistakes_in_commands(&proposal), Vec::<String>::new());

    Ok(proposal)
}

/// The variables with a plain value, as lines of the file.
fn variables(proposal: &Proposal) -> Vec<String> {
    let line = |output: &Output| match output {
        Output::Entry { path, key, value: Value::Text(value), .. } if path == places::VARIABLES => {
            Some(format!("{}={value}", key[0]))
        }

        _ => None,
    };

    proposal.outputs.iter().filter_map(line).collect()
}

/// The value at a place in one of the files.
fn entry<'p>(proposal: &'p Proposal, wanted: &[&str]) -> Option<&'p Value> {
    proposal.outputs.iter().find_map(|output| match output {
        Output::Entry { key, value, .. } if key == wanted => Some(value),
        _ => None,
    })
}

/// An empty variable counts as one that is not there, and then something else decides.
#[test]
fn only_those_who_are_named_get_an_answer() {
    let telegram = written(channel("telegram", vec![ids("people", &["1", "2"])])).unwrap();

    assert_eq!(
        variables(&telegram),
        [
            "TELEGRAM_ALLOWED_USERS=1,2",
            "TELEGRAM_ALLOW_ALL_USERS=false",
            "GATEWAY_ALLOWED_USERS=none",
            "TELEGRAM_GUEST_MODE=false",
            "TELEGRAM_ALLOW_BOTS=none",
            "TELEGRAM_GROUP_ALLOWED_CHATS=none",
            "TELEGRAM_ALLOWED_CHATS=none",
            "TELEGRAM_REQUIRE_MENTION=true",
        ]
    );

    assert_eq!(
        entry(&telegram, &["platforms", "telegram", "extra", "unauthorized_dm_behavior"]),
        Some(&text("ignore"))
    );

    let groups = vec![
        ids("people", &["1"]),
        ids("groups", &["-1", "-2"]),
        field("mention", Value::Bool(false)),
    ];

    assert_eq!(
        variables(&written(channel("telegram", groups)).unwrap())[5..],
        [
            "TELEGRAM_GROUP_ALLOWED_CHATS=-1,-2",
            "TELEGRAM_ALLOWED_CHATS=-1,-2",
            "TELEGRAM_REQUIRE_MENTION=false",
        ]
    );

    assert_eq!(
        variables(&written(channel("discord", vec![ids("people", &["1"])])).unwrap()),
        [
            "DISCORD_ALLOWED_USERS=1",
            "DISCORD_ALLOW_ALL_USERS=false",
            "GATEWAY_ALLOWED_USERS=none",
            "DISCORD_ALLOWED_ROLES=none",
            "DISCORD_ALLOW_BOTS=none",
            "DISCORD_ALLOWED_CHANNELS=none",
        ]
    );

    let whatsapp = written(channel("whatsapp", vec![ids("people", &["+391"])])).unwrap();

    assert_eq!(
        variables(&whatsapp),
        [
            "WHATSAPP_ALLOWED_USERS=391",
            "WHATSAPP_ALLOW_ALL_USERS=false",
            "GATEWAY_ALLOWED_USERS=none",
            "WHATSAPP_ENABLED=true",
            "WHATSAPP_MODE=bot",
            "WHATSAPP_DM_POLICY=allowlist",
            "WHATSAPP_GROUP_POLICY=disabled",
        ]
    );

    assert_eq!(whatsapp.commands[0].line(), "hermes whatsapp");
}

#[test]
fn a_channel_that_would_let_in_others_is_refused() {
    let refused = |platform: &str, more| written(channel(platform, more)).unwrap_err();

    for (platform, id) in [
        ("telegram", "*"),
        ("telegram", "@ada"),
        ("telegram", "-1"),
        ("discord", "ada"),
        ("whatsapp", "1@g.us"),
    ] {
        let why = refused(platform, vec![ids("people", &[id])]);

        assert!(why.contains("which is no ID of one person or group"), "{platform} {id}: {why}");
    }

    let nobody = refused("telegram", vec![ids("groups", &["-1"])]);

    assert!(nobody.contains("names nobody in `people`"), "{nobody}");

    for (platform, group) in [("discord", "2"), ("whatsapp", "2@g.us")] {
        let why = refused(platform, vec![ids("people", &["1"]), ids("groups", &[group])]);

        assert!(why.contains("Take `groups` out"), "{why}");
    }

    let one = channel("telegram", vec![ids("people", &["1"])]);
    let mut other = channel("telegram", vec![ids("people", &["2"])]);

    other.name = "work".to_owned();

    let why = Hermes.write(Scope::Home, &[setup(vec![one, other])]).unwrap_err().to_string();

    assert!(why.starts_with("the channels `family` and `work` are both on telegram"), "{why}");
}

/// The settings name a secret, and its value is in the file with the variables.
#[test]
fn a_secret_stands_beside_the_settings() {
    let server = |name: &str| {
        let key = Value::Secret(vec![Part::Secret(name.to_owned())]);
        let environment = Value::Map(vec![("KEY".to_owned(), key)]);

        block("mcp", "a", vec![ids("run", &["b"]), field("environment", environment)])
    };

    let proposal = written(server("CALENDAR_KEY")).unwrap();

    let Some(Value::Map(server_there)) = entry(&proposal, &["mcp_servers", "a"]) else {
        panic!("it is one entry");
    };

    let environment = &server_there.iter().find(|(name, _)| name == "env").unwrap().1;

    assert_eq!(
        *environment,
        Value::Map(vec![("KEY".to_owned(), text("${HERMES_CUSTOM_KEELA_CALENDAR_KEY_API_KEY}"))])
    );

    let secret = Value::Secret(vec![Part::Secret("CALENDAR_KEY".to_owned())]);

    assert_eq!(entry(&proposal, &["HERMES_CUSTOM_KEELA_CALENDAR_KEY_API_KEY"]), Some(&secret));

    // It never becomes a variable that means something to Hermes, such as one that starts a channel.
    for name in ["PATH", "GATEWAY_ALLOW_ALL_USERS", "TELEGRAM_BOT_TOKEN", "API_SERVER_KEY"] {
        let proposal = written(server(name)).unwrap();

        assert_eq!(entry(&proposal, &[name]), None);
    }
}

#[test]
fn a_schedule_is_a_record_that_keela_can_know_again() {
    let schedule = |channel: Option<Block>, to: Option<&str>| {
        let channel =
            channel.map(|channel| field("channels", Value::List(vec![Value::Block(channel)])));

        let fields = [
            field("cron", text("0 8 * * 1-5")),
            field("instructions", text("Say what is in my calendar.")),
        ];

        let to = to.map(|to| field("to", text(to)));

        block("schedule", "morning", fields.into_iter().chain(channel).chain(to).collect())
    };

    let at = |part: &'static str| ["jobs", "[id=keela-morning-6fb95c70]", part];
    let alone = written(schedule(None, None)).unwrap();

    assert_eq!(entry(&alone, &at("deliver")), Some(&text("local")));
    assert_eq!(entry(&alone, &at("name")), Some(&text("morning")));

    let telegram = channel("telegram", vec![ids("people", &["1"])]);
    let sent = written(schedule(Some(telegram), Some("1"))).unwrap();

    assert_eq!(entry(&sent, &at("deliver")), Some(&text("telegram:1")));

    let discord = channel("discord", vec![ids("people", &["1"])]);
    let why = written(schedule(Some(discord), Some("1"))).unwrap_err();

    assert!(why.contains("only has a way to name one person or group on Telegram"), "{why}");
}

/// Hermes would keep the next time of the old job.
#[test]
fn another_time_makes_another_job() {
    let id = |cron: &str, zone: Option<&str>| {
        let zone = zone.map(|zone| field("timezone", text(zone)));
        let fields = [field("cron", text(cron)), field("instructions", text("Do it."))];

        let proposal =
            written(block("schedule", "morning", fields.into_iter().chain(zone).collect()))
                .unwrap();

        let keys: Vec<_> = proposal
            .outputs
            .iter()
            .filter_map(|output| match output {
                Output::Entry { key, .. } if key[0] == "jobs" => Some(key[1].clone()),
                _ => None,
            })
            .collect();

        assert!(keys.iter().all(|key| *key == keys[0]), "{keys:?}");

        keys[0].clone()
    };

    let ids = BTreeSet::from([
        id("0 8 * * *", None),
        id("0 9 * * *", None),
        id("0 8 * * *", Some("Europe/Rome")),
        id("0 8 * * *", Some("Asia/Tokyo")),
    ]);

    assert_eq!(ids.len(), 4);
    assert_eq!(id("0 8 * * *", None), id("0 8 * * *", None));
}

#[test]
fn a_server_has_no_filter_that_does_nothing() {
    let server = |tools: &[&str], hidden: &[&str]| {
        let own = part(NAME, vec![ids("tools", tools), ids("hidden_tools", hidden)]);

        block("mcp", "a", [ids("run", &["b"])].into_iter().chain(own).collect())
    };

    let proposal = written(server(&["find", "delete"], &["delete"])).unwrap();

    let Some(Value::Map(server_there)) = entry(&proposal, &["mcp_servers", "a"]) else {
        panic!("it is one entry");
    };

    let Value::Map(tools) = &server_there.iter().find(|(name, _)| name == "tools").unwrap().1
    else {
        panic!("it has a filter");
    };

    assert_eq!(tools[0], ("include".to_owned(), list(["find".to_owned()])));

    assert!(written(server(&["*"], &["delete"])).unwrap_err().contains("Name each tool"));
}

/// What an export of some files has, and what it leaves out.
fn exported(files: &[(&str, &str)]) -> Export {
    let file = |(path, text): &(&str, &str)| Existing {
        path: (*path).to_owned(),
        text: (*text).to_owned(),
        is_executable: false,
    };

    Hermes.export(Scope::Home, &files.iter().map(file).collect::<Vec<_>>()).unwrap()
}

#[test]
fn an_export_never_lets_in_more_people_than_before() {
    for variables in [
        "TELEGRAM_BOT_TOKEN=a",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1,*",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=@ada",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nTELEGRAM_ALLOW_ALL_USERS=yes",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nTELEGRAM_GROUP_ALLOWED_CHATS=*",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nnothing",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nGATEWAY_ALLOWED_USERS=*",
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nGATEWAY_ALLOWED_USERS=2",
        "WHATSAPP_ENABLED=true\nWHATSAPP_ALLOWED_USERS=*",
    ] {
        let export = exported(&[(places::VARIABLES, variables)]);

        assert_eq!(export.blocks, [], "{variables}");
        assert_eq!(export.left.len(), 1, "{variables}: {:?}", export.left);
    }

    // A group has to be on both lists.
    let export = exported(&[(
        places::VARIABLES,
        "TELEGRAM_BOT_TOKEN=a\nTELEGRAM_ALLOWED_USERS=1\nTELEGRAM_GROUP_ALLOWED_CHATS=-1,-2\nTELEGRAM_ALLOWED_CHATS=-2,-3",
    )]);

    let channel = export.blocks[0].listed("channels").next().unwrap();

    assert_eq!(channel.words("groups").collect::<Vec<_>>(), ["-2"]);

    // Nothing says whether somebody has to name it, so a setup does not say that nobody has to.

    assert!(channel.field("mention").is_none());
}

/// The file has the passwords of a person, so an export says nothing of what is in it.
#[test]
fn an_export_never_has_a_value_of_a_variable() {
    let export = exported(&[(
        places::VARIABLES,
        "OPENROUTER_API_KEY=hunter2\nTELEGRAM_BOT_TOKEN=hunter3\nTELEGRAM_ALLOWED_USERS=1\n",
    )]);

    let whole = serde_json::to_string(&export).unwrap();

    assert!(!whole.contains("hunter"), "{whole}");
    assert!(whole.contains("TELEGRAM_BOT_TOKEN"), "{whole}");
}

#[test]
fn a_server_that_a_setup_cannot_have_is_left_out() {
    for server in [
        "{ url: 'https://a.example/sse', transport: sse }",
        "{ command: a, url: 'https://a.example/mcp' }",
        "{ command: a, args: ['${B}'] }",
        "{ command: a, tools: { include: 1 } }",
        "{ enabled: true }",
    ] {
        let export = exported(&[(places::SETTINGS, &format!("mcp_servers: {{ a: {server} }}\n"))]);

        assert_eq!(export.blocks, [], "{server}");
        assert_eq!(export.left.len(), 1, "{server}: {:?}", export.left);
    }
}

#[test]
fn a_job_that_is_no_schedule_is_left_out() {
    const FINE: &str = r#"{ "id": "a", "name": "A", "prompt": "Do it.", "enabled": true,
        "schedule": { "kind": "cron", "expr": "0 8 * * *" }, "deliver": "local", "script": null, "repeat": { "times": null } }"#;

    let job = |from: &str, to: &str| {
        assert!(FINE.contains(from));

        let file = format!(r#"{{ "jobs": [{}] }}"#, FINE.replace(from, to));

        exported(&[(places::JOBS, &file)])
    };

    let fine = job("Do it.", "Do it.");

    assert_eq!(fine.blocks[0].listed("schedules").next().unwrap().name, "a");

    // It would run beside the one that a setup makes.

    assert!(fine.left[0].why.contains("`hermes cron remove a`"), "{:?}", fine.left);

    for id in ["keela-a", "keela-a-0123abcd"] {
        let own = job(r#""id": "a""#, &format!(r#""id": "{id}""#));

        assert_eq!(own.blocks, fine.blocks);
        assert_eq!(own.left, []);
    }

    let limited = job(r#""times": null"#, r#""times": 5"#);

    assert_eq!(limited.blocks, fine.blocks);
    assert!(limited.left.iter().any(|left| left.why.contains("only runs some times")));

    for (from, to) in [
        (r#""enabled": true"#, r#""enabled": false"#),
        (r#""enabled": true"#, r#""state": "paused""#),
        (r#""script": null"#, r#""script": "a.sh""#),
        (r#""script": null"#, r#""monitor_url": "https://a.example""#),
        (r#""deliver": "local""#, r#""deliver": "telegram:9""#),
        (r#""kind": "cron""#, r#""kind": "interval", "minutes": 5"#),
        (r#""Do it.""#, r#""""#),
    ] {
        let export = job(from, to);

        assert_eq!(export.blocks, [], "{to}");
        assert_eq!(export.left.len(), 1, "{to}: {:?}", export.left);
    }
}

/// Both are on each platform, and the rule for all of them is there once.
#[test]
fn two_channels_share_the_rule_for_every_platform() {
    let telegram = channel("telegram", vec![ids("people", &["1"])]);

    let mut discord = channel("discord", vec![ids("people", &["2"])]);

    discord.name = "friends".to_owned();

    let proposal = Hermes.write(Scope::Home, &[setup(vec![telegram, discord])]).unwrap();
    let all = variables(&proposal);

    assert_eq!(all.iter().filter(|line| *line == "GATEWAY_ALLOWED_USERS=none").count(), 1);
}
