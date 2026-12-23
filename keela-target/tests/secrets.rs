//! What a person keeps for themselves does not end in what they share.

use keela_target::{Block, hide, suspects};
use serde_json::{Value, from_value, json};

fn server(name: &str, field: &str, entries: &[(&str, &str)]) -> Value {
    let entries: Vec<_> =
        entries.iter().map(|(key, value)| json!([key, { "text": value }])).collect();

    json!({ "kind": "mcp", "name": name, "fields": [{ "name": field, "value": { "map": entries } }] })
}

fn agent(field: &str, value: &Value) -> Value {
    json!({ "kind": "agent", "name": "a", "fields": [{ "name": field, "value": value }] })
}

fn blocks(blocks: &[Value]) -> Vec<Block> {
    blocks.iter().map(|block| from_value(block.clone()).unwrap()).collect()
}

#[test]
fn every_value_of_a_server_becomes_a_name() {
    let mut found = blocks(&[
        server("one", "environment", &[("TOKEN", "first"), ("log-level", "debug"), ("1st", "x")]),
        server("two", "environment", &[("TOKEN", "second")]),
        server("same", "environment", &[("TOKEN", "first")]),
        server("web-one", "headers", &[("Authorization", "Bearer third"), ("X-Key", "fourth")]),
    ]);

    let hidden = hide(&mut found);
    let text = serde_json::to_string(&found).unwrap();

    for value in ["first", "second", "third", "fourth", "debug"] {
        assert!(!text.contains(value), "{text}");
    }

    assert!(text.contains(r#"{"text":"Bearer "},{"secret":"WEB_ONE_AUTHORIZATION"}"#), "{text}");

    let names: Vec<_> = hidden.names().collect();

    assert_eq!(
        names,
        ["LOG_LEVEL", "SECRET_1ST", "TOKEN", "TWO_TOKEN", "WEB_ONE_AUTHORIZATION", "WEB_ONE_X_KEY"]
    );
}

#[test]
fn a_name_that_is_there_keeps_its_meaning() {
    let known = json!({ "kind": "mcp", "name": "known", "fields": [{ "name": "environment",
        "value": { "map": [["KEY", { "secret": [{ "secret": "TOKEN" }] }]] } }] });

    let mut found = blocks(&[server("other", "environment", &[("TOKEN", "first")]), known.clone()]);
    let hidden = hide(&mut found);

    assert_eq!(hidden.names().collect::<Vec<_>>(), ["OTHER_TOKEN", "TOKEN"]);
    assert_eq!(serde_json::to_value(&found[1]).unwrap(), known);
}

fn is_suspect(field: &str, value: &Value) -> bool {
    let mut found = blocks(&[
        agent(field, value),
        server("m", "environment", &[("KEY", "correct horse battery"), ("LEVEL", "1")]),
    ]);

    let hidden = hide(&mut found);
    let found = suspects(&found, &hidden);

    assert!(
        found.iter().all(|one| one.place == format!("`{field}` of the agent `a`")),
        "{found:?}"
    );

    !found.is_empty()
}

// These keys are made up, and in pieces so that nobody takes them for real ones.
#[test]
fn a_text_that_looks_like_a_secret_is_found() {
    for text in [
        concat!("Use sk", "-abc123def456ghi."),
        concat!("key: gh", "p_0123456789abcdef"),
        concat!("(AK", "IA0123456789ABCD)"),
        "-----BEGIN OPENSSH PRIVATE KEY-----",
        "https://me:hunter22@example.com/a",
        "https://example.com/mcp?a=1&api_key=0123456789",
        "Log in with password: hunter22!",
        "TOKEN=0123456789",
        "say correct horse battery to it",
        "Q7fK2mX9pL4vR8sT1wY6zB3nC5dG0hJa",
    ] {
        assert!(is_suspect("instructions", &json!({ "text": text })), "{text}");
    }

    let words = |words: &[&str]| json!({ "list": words.iter().map(|word| json!({ "text": word })).collect::<Vec<_>>() });

    assert!(is_suspect("run", &words(&["server", "--token", "0123456789"])));
    assert!(!is_suspect("run", &words(&["server", "--token", "$TOKEN", "--port", "8080"])));
}

#[test]
fn an_ordinary_text_is_no_secret() {
    for text in [
        "Look for bugs first. Name the file and the line of each one: 1 is enough.",
        "The token is in $TOKEN, and the password: ask for it.",
        "See https://example.com/a?page=2 and https://me@example.com",
        "Commit 0123456789abcdef0123456789abcdef01234567 broke it.",
        "keela-target/src/some_long_name_of_a_file_that_goes_on.rs",
        "Set token=$TOKEN or --token=<token>.",
        "task-force and risk-averse are words",
    ] {
        assert!(!is_suspect("instructions", &json!({ "text": text })), "{text}");
    }
}
