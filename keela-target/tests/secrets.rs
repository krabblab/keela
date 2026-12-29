//! What a person keeps for themselves does not end in what they share.

use keela_target::{Block, Left, cover, hide, suspects};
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

    let hidden = hide(&mut found, "desk");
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
fn the_token_of_a_channel_becomes_a_name() {
    let mut found = blocks(&[json!({ "kind": "channel", "name": "family", "fields": [
        { "name": "platform", "value": { "text": "telegram" } },
        { "name": "token", "value": { "text": "first" } },
    ] })]);

    let hidden = hide(&mut found, "desk");
    let text = serde_json::to_string(&found).unwrap();

    assert!(!text.contains("first"), "{text}");
    assert!(text.contains(r#"{"text":"telegram"}"#), "{text}");
    assert_eq!(hidden.names().collect::<Vec<_>>(), ["FAMILY_TOKEN"]);
}

#[test]
fn a_name_that_is_there_keeps_its_meaning() {
    let known = json!({ "kind": "mcp", "name": "known", "fields": [{ "name": "environment",
        "value": { "map": [["KEY", { "secret": [{ "secret": "TOKEN" }] }]] } }] });

    let mut found = blocks(&[server("other", "environment", &[("TOKEN", "first")]), known.clone()]);
    let hidden = hide(&mut found, "desk");

    assert_eq!(hidden.names().collect::<Vec<_>>(), ["OTHER_TOKEN", "TOKEN"]);
    assert_eq!(serde_json::to_value(&found[1]).unwrap(), known);
}

fn is_suspect(field: &str, value: &Value) -> bool {
    let mut found = blocks(&[
        agent(field, value),
        server(
            "m",
            "environment",
            &[
                ("KEY", "correct horse battery"),
                ("LEVEL", "1"),
                ("NODE_ENV", "production"),
                ("ADDRESS", "http://localhost:8080"),
                ("REGION", "eu-central-1"),
                ("MODEL", "a-model-4-mini"),
            ],
        ),
    ]);

    let hidden = hide(&mut found, "desk");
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
        "-----BEGIN PGP PRIVATE KEY BLOCK-----",
        "https://me:hunter22@example.com/a",
        "https://example.com/mcp?a=1&api_key=0123456789",
        "Log in with password: hunter22!",
        "TOKEN=0123456789",
        "say correct horse battery to it",
        "Q7fK2mX9pL4vR8sT1wY6zB3nC5dG0hJa",
        "curl -H 'Authorization: Bearer abc12345xyz' https://a.b",
        "Authorization: Token abc12345xyz",
        r#"{"token": "abc12345xyz"}"#,
        r#"{\"apiKey\": \"abc12345xyz\"}"#,
        "api_key = \"abc12345xyz\"",
        "run it with --token abc12345xyz",
        "run it with --api-key=correcthorse",
        "DB_PASS=hunter22x",
        "docker run -e PASS=hunter22x and --pass hunter22x",
        "openai_key = \"abc12345xyz\"",
        "curl -u me:hunter22x https://a.b",
        "**Password:** hunter22x",
        "The password:\n  hunter22x",
        concat!("whs", "ec_abc12345xyz"),
        "run it with --key abc12345xyz",
        "password: correcthorsebattery",
        "SECRET_KEY=abc12345xyz",
        "OPENAI_KEY=abc12345xyz",
        "https://a.b/c?key=abc12345xyz",
        concat!("eyJ", "hbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc-DEF_123"),
        concat!("https://hooks.slack.com/", "services/T0000/B0000/abcdefghijkl"),
    ] {
        assert!(is_suspect("instructions", &json!({ "text": text })), "{text}");
    }

    let words = |words: &[&str]| json!({ "list": words.iter().map(|word| json!({ "text": word })).collect::<Vec<_>>() });

    assert!(is_suspect("run", &words(&["server", "--token", "0123456789"])));
    assert!(is_suspect("run", &words(&["server", "--api-key", "correcthorse"])));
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
        "Never touch production, and look at http://localhost:8080 first.",
        "npm_config_cache=1 hf_hub_download sk-learn-pipelines",
        "API_KEY=your-api-key and token=<your-token-1234>",
        "token = os.environ['API_TOKEN_1']",
        "const token = process.env.TOKEN_1; api_key = get_key_1()",
        "https://user:password@host.example",
        "The primary_key: 1234567890 is no secret, and a basic understanding helps.",
        "Tokens: 12345678 of them",
        "Pass the --token argument, or use the --api-key parameter.",
        "docker build --secret id=npmrc,src=.npmrc .",
        "token: ask-the-user",
        r#"{"password": "required"}"#,
        "if (token===undefined) stop",
        "SORT_KEY=created_at CACHE_KEY=deps-v2-linux",
        "The basic utf8-encoded form, and a bypass: 12345678",
        "postgres://postgres:postgres@localhost/a",
        "It runs in eu-central-1 with a-model-4-mini.",
    ] {
        assert!(!is_suspect("instructions", &json!({ "text": text })), "{text}");
    }
}

#[test]
fn a_part_of_a_header_is_hidden_and_what_is_between_stays() {
    let secret = |name: &str| json!({ "secret": name });

    let text = |text: &str| json!({ "text": text });

    let header = |parts: &[Value]| {
        json!({ "kind": "mcp", "name": "m", "fields": [{ "name": "headers",
            "value": { "map": [["A", { "secret": parts }]] } }] })
    };

    let mut found = blocks(&[
        header(&[text("hunter22-"), secret("REGION")]),
        header(&[text("Basic "), secret("NAME"), text(":"), secret("WORD")]),
    ]);

    hide(&mut found, "desk");

    let found = serde_json::to_value(&found).unwrap();

    assert_eq!(found[0], header(&[secret("M_A"), secret("REGION")]));
    assert_eq!(found[1], header(&[text("Basic "), secret("NAME"), text(":"), secret("WORD")]));
}

#[test]
fn an_option_of_a_target_can_have_secrets() {
    let mut found = blocks(&[json!({ "kind": "mcp", "name": "m", "fields": [{ "name": "desk",
        "value": { "block": { "kind": "desk", "name": "", "fields": [{ "name": "extra",
            "value": { "map": [["PASS", { "text": "hunter22" }]] } }] } } }] })]);

    let hidden = hide(&mut found, "desk");

    assert!(!serde_json::to_string(&found).unwrap().contains("hunter22"));
    assert_eq!(hidden.names().collect::<Vec<_>>(), ["PASS"]);
}

#[test]
fn a_name_can_be_a_secret_itself() {
    let key = concat!("gh", "p_0123456789abcdef");

    let mut found = blocks(&[
        server("m", "environment", &[(key, "1")]),
        json!({ "kind": "skill", "name": "s", "fields": [{ "name": "files",
            "value": { "map": [[key, { "text": "a text" }]] } }] }),
    ]);

    let hidden = hide(&mut found, "desk");
    let places: Vec<_> = suspects(&found, &hidden).into_iter().map(|one| one.place).collect();

    assert_eq!(hidden.names().collect::<Vec<_>>(), ["SECRET"]);
    assert_eq!(places, ["`environment` of the mcp `m`", "`files` of the skill `s`"]);
}

#[test]
fn what_is_missing_is_named_without_secrets() {
    let left = |what: &str, why: &str| Left { what: what.to_owned(), why: why.to_owned() };

    let mut found = [
        left(".desk/a", "it has password: hunter22"),
        left("token=abc12345xyz", "nobody knows it"),
        left(".desk/b", "it is no text"),
    ];

    cover(&mut found, &hide(&mut [], "desk"));

    assert_eq!(found[0].what, ".desk/a");
    assert!(!format!("{found:?}").contains("hunter22") && !found[1].what.contains("abc12345xyz"));
    assert_eq!(found[2], left(".desk/b", "it is no text"));
}

#[test]
fn a_text_made_to_take_long_does_not() {
    let start = std::time::Instant::now();

    is_suspect("instructions", &json!({ "text": "token=".repeat(160_000) }));
    is_suspect("instructions", &json!({ "text": "-".repeat(1_000_000) }));

    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
