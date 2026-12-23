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
        ("agent.allow", "run"),
        ("agent.deny", "read"),
        ("hook", "on"),
        ("hook", "run"),
        ("hook", "tools"),
        ("mcp", "run"),
        ("mcp", "url"),
        ("mcp", "environment"),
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
            "server files: runs `files`",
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
