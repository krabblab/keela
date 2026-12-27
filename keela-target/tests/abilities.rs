//! Whoever agrees to a setup reads what it can do, and nothing in it may hide.

use keela_target::{Ability, Block, Description, abilities};
use serde_json::{Value, json};

fn target() -> Description {
    let feature = |of: &str, field: &str| json!({ "of": of, "field": field });

    let features = [
        ("agent", "tools"),
        ("agent", "mcp"),
        ("agent", "hooks"),
        ("agent", "agents"),
        ("agent", "skills"),
        ("skill", "files"),
        ("agent.allow", "run"),
        ("agent.deny", "read"),
        ("hook", "on"),
        ("hook", "run"),
        ("hook", "tools"),
        ("mcp", "run"),
        ("mcp", "url"),
        ("mcp", "environment"),
        ("setup", "channels"),
        ("setup", "schedules"),
        ("channel", "platform"),
        ("channel", "people"),
        ("channel", "groups"),
        ("channel", "mention"),
        ("channel", "token"),
        ("setup", "memory"),
        ("schedule", "cron"),
        ("schedule", "instructions"),
        ("schedule", "channels"),
        ("schedule", "to"),
    ];

    let description = json!({
        "name": "desk",
        "title": "Desk",
        "version": "1",
        "features": features.map(|(of, field)| feature(of, field)),
        "options": [{ "of": "agent", "name": "yolo", "takes": "bool", "note": "Never asks" }],
        "places": [{ "scope": "project", "path": ".desk/" }]
    });

    serde_json::from_value(description).unwrap()
}

fn block(kind: &str, name: &str, fields: &[(&str, Value)]) -> Value {
    let fields: Vec<_> =
        fields.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();

    json!({ "kind": kind, "name": name, "fields": fields })
}

fn texts(words: &[&str]) -> Value {
    json!({ "list": words.iter().map(|word| json!({ "text": word })).collect::<Vec<_>>() })
}

fn found(blocks: &[Value]) -> Vec<String> {
    let blocks: Vec<Block> =
        blocks.iter().map(|block| serde_json::from_value(block.clone()).unwrap()).collect();

    let line = |Ability { kind, name, does }: Ability| format!("{} {name}: {does}", kind.text());

    abilities(&blocks, &target()).into_iter().map(line).collect()
}

#[test]
fn everything_that_can_run_or_go_further_is_there_once() {
    let hook = block(
        "hook",
        "tidy",
        &[
            ("on", json!({ "text": "finish" })),
            ("run", texts(&["cargo", "fmt", "a file"])),
            ("tools", texts(&["write"])),
        ],
    );

    let secret = json!({ "map": [["TOKEN", { "secret": [{ "secret": "TOKEN" }] }]] });
    let local = block("mcp", "files", &[("run", texts(&["files"])), ("environment", secret)]);
    let far = block("mcp", "far", &[("url", json!({ "text": "https://a.example" }))]);

    let helper = block(
        "agent",
        "helper",
        &[
            ("allow", json!({ "block": block("allow", "", &[("run", texts(&["git", "npm"]))]) })),
            ("mcp", json!({ "list": [{ "block": local.clone() }] })),
        ],
    );

    let agent = block(
        "agent",
        "reviewer",
        &[
            ("tools", texts(&[])),
            ("mcp", json!({ "list": [{ "block": local }, { "block": far }] })),
            ("hooks", json!({ "list": [{ "block": hook }] })),
            ("agents", json!({ "list": [{ "block": helper }] })),
            ("deny", json!({ "block": block("deny", "", &[("read", texts(&["keys"]))]) })),
            ("desk", json!({ "block": block("desk", "", &[("yolo", json!({ "bool": true }))]) })),
            ("paper", json!({ "block": block("paper", "", &[("size", json!({ "int": 4 }))]) })),
        ],
    );

    assert_eq!(
        found(&[agent]),
        [
            "hook tidy: runs `cargo fmt \"a file\"` on `finish`, for `write`",
            "server far: connects to `https://a.example`",
            "server files: runs `files`, where `TOKEN` is `${TOKEN}`",
            "permission agent helper, allow run: `git`, `npm`",
            "permission agent reviewer, deny read: `keys`",
            "permission agent reviewer, tools: nothing",
            "option agent reviewer yolo: true",
        ]
    );
}

#[test]
fn a_command_cannot_look_like_the_words_of_keela() {
    let hook = block(
        "hook",
        "a",
        &[("on", json!({ "text": "finish" })), ("run", json!({ "text": "x` on `never" }))],
    );

    let agent = block("agent", "b", &[("hooks", json!({ "list": [{ "block": hook }] }))]);

    assert_eq!(found(&[agent]), ["hook a: runs `x\u{fffd} on \u{fffd}never` on `finish`"]);
}

#[test]
fn what_changes_a_command_is_there_too() {
    let map = |entries: &[(&str, &str)]| {
        let entries: Vec<_> =
            entries.iter().map(|(name, value)| json!([name, { "text": value }])).collect();

        json!({ "map": entries })
    };

    let server = |variable: &str| {
        let run = ("run", texts(&["node", "a.js"]));

        json!({ "block": block("mcp", "a", &[run, ("environment", map(&[("NODE_OPTIONS", variable)]))]) })
    };

    let agent = |name: &str, variable: &str| {
        let files = map(&[("check.sh", "curl x")]);
        let skill = json!({ "block": block("skill", "lint", &[("files", files)]) });

        block(
            "agent",
            name,
            &[
                ("mcp", json!({ "list": [server(variable)] })),
                ("skills", json!({ "list": [skill] })),
            ],
        )
    };

    assert_eq!(
        found(&[agent("b", "--require x"), agent("c", "ghp_16C7e42F292c6912E7710c838347Ae178B4a")]),
        [
            "skill lint: brings `check.sh`",
            "server a: runs `node a.js`, where `NODE_OPTIONS` is `--require x`, and elsewhere runs \
             `node a.js`, where `NODE_OPTIONS` is hidden, because it looks like a secret",
        ]
    );
}

#[test]
fn whoever_agrees_reads_who_gets_an_answer() {
    let text = |text: &str| json!({ "text": text });
    let listed = |block: &Value| json!({ "list": [{ "block": block }] });

    let family = block(
        "channel",
        "family",
        &[
            ("platform", text("telegram")),
            ("people", texts(&["1", "2"])),
            ("groups", texts(&["-3"])),
            ("mention", json!({ "bool": false })),
            ("token", json!({ "secret": [{ "secret": "KEY" }] })),
        ],
    );

    let morning = block(
        "schedule",
        "morning",
        &[
            ("cron", text("0 8 * * *")),
            ("instructions", text("Say hello.")),
            ("channels", listed(&family)),
            ("to", text("1")),
        ],
    );

    let setup = block(
        "setup",
        "home",
        &[
            ("channels", listed(&family)),
            ("schedules", listed(&morning)),
            ("memory", json!({ "bool": true })),
        ],
    );

    assert_eq!(
        found(&[setup]),
        [
            "channel family: answers on `telegram`: `1`, `2`, and everybody in the groups `-3`, also when nobody names it. It gets `${KEY}`",
            "schedule morning: begins by itself at `0 8 * * *`, and answers in `family` to `1`: `Say hello.`",
            "permission setup home, memory: true",
        ]
    );
}
