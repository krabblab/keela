//! A plugin gets only what its target has.

use keela_target::{Block, Description, only_for};
use serde_json::{Value, from_value, json};

fn target() -> Description {
    from_value(json!({
        "name": "desk", "title": "Desk", "version": "1", "options": [], "places": [],
        "features": [
            { "of": "agent", "field": "instructions" },
            { "of": "agent", "field": "tools", "words": ["read"] },
            { "of": "agent", "field": "hooks" },
            { "of": "agent.allow", "field": "read" },
            { "of": "hook", "field": "on", "words": ["finish"] },
            { "of": "hook", "field": "tools", "words": ["read"] },
            { "of": "hook", "field": "run" }
        ]
    }))
    .unwrap()
}

fn block(kind: &str, name: &str, fields: &Value) -> Value {
    let fields = fields.as_object().unwrap().iter();

    let fields: Vec<_> =
        fields.map(|(name, value)| json!({ "name": name, "value": value })).collect();

    json!({ "kind": kind, "name": name, "fields": fields })
}

fn texts(words: &[&str]) -> Value {
    json!({ "list": words.iter().map(|word| json!({ "text": word })).collect::<Vec<_>>() })
}

fn read(blocks: &[Value]) -> Vec<Block> {
    blocks.iter().map(|block| from_value(block.clone()).unwrap()).collect()
}

fn reduced(blocks: &[Value]) -> Vec<Block> {
    only_for(&read(blocks), &target())
}

#[test]
fn what_a_target_lacks_does_not_arrive() {
    let hook = |name, on| {
        let tools = if name == "edits" { "edit" } else { "read" };

        let fields =
            json!({ "on": { "text": on }, "run": { "text": "fmt" }, "tools": texts(&[tools]) });

        json!({ "block": block("hook", name, &fields) })
    };

    let whole = block(
        "agent",
        "a",
        &json!({
            "targets": texts(&["desk", "phone"]),
            "instructions": { "text": "b" },
            "model": { "text": "c" },
            "tools": texts(&["read", "edit"]),
            "hooks": { "list": [hook("known", "finish"), hook("edits", "finish")] },
            "allow": { "block": block("allow", "", &json!({ "read": texts(&["d"]), "run": texts(&["e"]) })) },
            "desk": { "block": block("desk", "", &json!({ "color": { "text": "red" } })) },
            "phone": { "block": block("phone", "", &json!({ "size": { "text": "big" } })) }
        }),
    );

    // A hook without its tools could be taken for one that runs with every tool.
    let left = block(
        "agent",
        "a",
        &json!({
            "instructions": { "text": "b" },
            "tools": texts(&["read"]),
            "hooks": { "list": [hook("known", "finish")] },
            "allow": { "block": block("allow", "", &json!({ "read": texts(&["d"]) })) },
            "desk": { "block": block("desk", "", &json!({ "color": { "text": "red" } })) }
        }),
    );

    assert_eq!(reduced(&[whole]), read(&[left]));
}

#[test]
fn a_list_that_loses_everything_stays_a_limit() {
    let none = block("agent", "a", &json!({ "tools": texts(&["edit"]) }));

    let empty = block("agent", "a", &json!({ "tools": texts(&[]) }));

    assert_eq!(reduced(&[none]), read(&[empty]));
}

#[test]
fn a_plugin_does_not_hear_what_was_optional() {
    let field = json!({ "name": "tools", "value": texts(&["read"]), "is_optional": true });

    assert_eq!(
        reduced(&[json!({ "kind": "agent", "name": "a", "fields": [field] })]),
        read(&[block("agent", "a", &json!({ "tools": texts(&["read"]) }))])
    );
}
