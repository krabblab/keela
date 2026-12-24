//! What is left of a setup for those who install it.

mod support;

use std::collections::HashMap;

use keela_compiler::{Setup, setup};
use keela_types::{Project, checked};
use serde_json::{Value, json};
use support::targets;

fn declared(source: &str) -> Result<Setup, String> {
    let files = HashMap::from([("main".to_owned(), source.to_owned())]);
    let project = Project::load(&files, "main").unwrap().for_targets(targets());

    let checked = checked(&project).unwrap_or_else(|problems| {
        panic!("{:?}", problems.iter().map(|problem| project.describe(problem)).collect::<Vec<_>>())
    });

    setup(&checked).unwrap().map_err(|problem| project.describe(&problem))
}

fn told(source: &str) -> Value {
    serde_json::to_value(&declared(source).unwrap().blocks).unwrap()
}

#[test]
fn only_what_is_public_is_told_in_the_order_of_the_source() {
    let told = told(
        r#"
pub const others = [agent "c" {}, agent "d" {}]
agent hidden {}
pub agent a { agents = [hidden] }
pub const number = 1
"#,
    );

    assert_eq!(
        told,
        json!([
            { "kind": "agent", "name": "c", "fields": [] },
            { "kind": "agent", "name": "d", "fields": [] },
            { "kind": "agent", "name": "a", "fields": [{ "name": "agents", "value": { "list": [
                { "block": { "kind": "agent", "name": "hidden", "fields": [] } },
            ] } }] },
        ])
    );
}

#[test]
fn values_keep_their_units_and_every_digit() {
    let told = told(
        r#"
pub agent a {
  budget = 0.10.usd
  timeout = 1.5.minutes
  desk { turns = 3, color = "red" }
}
"#,
    );

    assert_eq!(
        told[0]["fields"],
        json!([
            { "name": "budget", "value": { "usd": "0.1" } },
            { "name": "timeout", "value": { "duration": "90" } },
            { "name": "desk", "value": { "block": { "kind": "desk", "fields": [
                { "name": "turns", "value": { "int": 3 } },
                { "name": "color", "value": { "text": "red" } },
            ] } } },
        ])
    );
}

#[test]
fn a_secret_is_told_by_its_name_and_never_becomes_a_text() {
    let told = told(
        r#"
const key = secret("KEY")
const user = "ada"

pub mcp search {
  url = "https://search.example.com"
  headers = { "A" = "{user}:{key}{"!"}", "B" = key, "C" = "plain" }
}
"#,
    );

    assert_eq!(
        told[0]["fields"][1]["value"],
        json!({ "map": [
            ["A", { "secret": [{ "text": "ada:" }, { "secret": "KEY" }, { "text": "!" }] }],
            ["B", { "secret": [{ "secret": "KEY" }] }],
            ["C", { "text": "plain" }],
        ] })
    );
}

#[test]
fn a_changed_copy_keeps_the_rest_also_inside_of_its_blocks() {
    let told = told(
        r#"
agent base {
  model = "a"
  desk { turns = 3, color = "red" }
}

pub const copy = base with { name = "new", model = "b", desk { turns = 4 } }
"#,
    );

    assert_eq!(
        told,
        json!([{ "kind": "agent", "name": "new", "fields": [
            { "name": "model", "value": { "text": "b" } },
            { "name": "desk", "value": { "block": { "kind": "desk", "fields": [
                { "name": "turns", "value": { "int": 4 } },
                { "name": "color", "value": { "text": "red" } },
            ] } } },
        ] }])
    );
}

#[test]
fn what_may_be_left_out_is_named_once_for_each_target() {
    let source = r#"
hook tidy { on = finish, run = "true" }

pub agent a {
  targets = [desk, phone]
  hooks = optional([tidy])
  tools = optional([read, edit])
}
"#;

    let (mistakes, omitted) = declared(source).unwrap().verify(&targets());

    let omitted: Vec<_> =
        omitted.iter().map(|omission| (&*omission.target, &*omission.what)).collect();

    assert_eq!(mistakes, []);

    assert_eq!(
        omitted,
        [("phone", "`hooks` of the agent `a`"), ("phone", "`edit` in `tools` of the agent `a`"),]
    );
}

/// Each level holds the one below twice, so its copy would be larger than any machine.
#[test]
fn a_setup_that_grows_with_each_copy_is_refused() {
    let mut source = String::from("agent a0 {}\n");

    for level in 1..=40 {
        source += &format!("agent a{level} {{ agents = [a{0}, a{0}] }}\n", level - 1);
    }

    source += "pub const all = [a40]\n";

    assert_eq!(
        declared(&source).unwrap_err(),
        "main.keela:42:1: this is too much for one setup, with everything in it. Share less \
         between its parts, or split it into several files"
    );
}

/// The messages for a source, each with its place.
fn mistakes(source: &str) -> Vec<String> {
    let setup = declared(source).unwrap();
    let files = HashMap::from([("main".to_owned(), source.to_owned())]);
    let project = Project::load(&files, "main").unwrap();
    let (problems, _) = setup.verify(&targets());

    problems.iter().map(|problem| project.describe(problem)).collect()
}

#[test]
fn a_limit_that_a_target_cannot_hold_is_never_left_out() {
    let mistakes = mistakes(
        r#"
hook tidy { on = after_tool, run = "true", tools = optional([edit]) }

pub setup mine {
  targets = [phone]
  tools = optional([read])
}

pub agent a {
  targets = [phone]
  deny { read = [".env"] }
}
"#,
    );

    assert_eq!(
        mistakes,
        [
            "main.keela:6:3: Phone cannot hold this setup to `tools`. Without it more would be \
             possible there, so it cannot be optional. Remove it, or take `phone` out of `targets`",
            "main.keela:11:10: Phone cannot hold this agent to `deny.read`. Without it more would \
             be possible there, so it cannot be optional. Remove it, or take `phone` out of \
             `targets`",
        ]
    );
}

#[test]
fn names_that_some_system_takes_for_another_file_are_refused() {
    for path in [
        "/etc/passwd",
        "../a",
        "a//b",
        "a/./b",
        "a\\\\b",
        "c:a",
        "com1",
        "LPT9.txt",
        "con .txt",
        "nul",
        "a.",
        " a",
        "\u{e9}",
        "a\u{202e}b",
        "",
    ] {
        let source = format!(
            "pub skill s {{ description = \"d\", instructions = \"i\", files = {{ \"{path}\" = \"\" }} }}"
        );

        assert_eq!(mistakes(&source).len(), 1, "{path:?}");
    }

    for (first, second) in [("A.md", "a.md"), ("x", "x/y"), ("X", "x/y/z")] {
        let source = format!(
            "pub skill s {{ description = \"d\", instructions = \"i\", files = {{ \"{first}\" = \"\", \
             \"{second}\" = \"\", \"x.a\" = \"\" }} }}"
        );

        let mistakes = mistakes(&source);

        assert!(mistakes[0].contains("cannot both be there"), "{mistakes:?}");
    }

    assert_eq!(
        mistakes("pub agent \"Rev\" {}\npub agent \"rev\" { model = \"m\" }\n"),
        ["main.keela:2:5: there is another agent with the name `Rev`. Give one of them another \
             name. A changed copy gets one with `with { name = \"...\" }`"]
    );
}

#[test]
fn a_server_gets_names_and_addresses_that_mean_one_thing() {
    let server = |fields: &str| mistakes(&format!("pub mcp s {{ {fields} }}"));

    for fields in [
        r#"run = [""]"#,
        r#"run = ["a"], environment = { "A=B" = "1" }"#,
        r#"url = "javascript:x""#,
        r#"url = "https://a b""#,
        r#"url = "https://a.example", headers = { "A: b" = "1" }"#,
        r#"url = "https://a.example", headers = { "A" = "1\nB: 2" }"#,
        r#"url = "https://a.example", headers = { "X-Key" = "1", "x-key" = "2" }"#,
        r#"url = "https://a.example", headers = { "A" = "{secret("K")}\n" }"#,
    ] {
        assert_eq!(server(fields).len(), 1, "{fields}");
    }

    assert_eq!(
        server(r#"url = "http://[::1]:80/mcp", headers = { "X-Key" = secret("K") }"#),
        [""; 0]
    );
}

/// One limit holds for the whole setup, however many blocks share it.
#[test]
fn many_blocks_with_the_same_large_text_are_refused() {
    let mut source = format!("const large = \"{}\"\n", "a".repeat(1_000_000));

    for index in 0..20 {
        source += &format!("pub agent a{index} {{ instructions = large }}\n");
    }

    assert!(declared(&source).unwrap_err().contains("this is too much for one setup"));
}

#[test]
fn blocks_that_nobody_would_find_are_reported() {
    for source in [
        "pub const all = { \"a\" = agent \"a\" {} }",
        "record Team { lead: Agent }\npub const team = Team { lead = agent \"a\" {} }",
        "record Team { lead: Agent }\npub const teams = [Team { lead = agent \"a\" {} }]",
    ] {
        assert!(declared(source).unwrap_err().contains("inside of something else"), "{source}");
    }

    assert!(declared("record Node { next: List<Node> }\npub const a = Node { next = [] }").is_ok());
}

/// It would take minutes if each file were compared with all the others.
#[test]
fn very_many_files_take_no_more_time_each() {
    let source = r#"
fn many() -> Map<String, String> {
  var all: Map<String, String> = {}

  for number in 1 to 40000 { all = all.set("f{number}", "") }

  return all
}

pub skill s { description = "d", instructions = "i", files = many() }
"#;

    let setup = declared(source).unwrap();
    let begin = std::time::Instant::now();

    assert_eq!(setup.verify(&targets()).0, []);
    assert!(begin.elapsed().as_secs() < 3);
}

/// An agent could take one that is not more than nothing for no limit at all.
#[test]
fn a_limit_is_more_than_nothing() {
    for (source, wanted) in [
        (
            "pub agent a { budget = -5.usd }",
            "`budget` has to be more than nothing, and this is -5.00 USD",
        ),
        (
            "pub agent a { budget = 0.usd }",
            "`budget` has to be more than nothing, and this is 0.00 USD",
        ),
        (
            "pub agent a { budget = optional(1.usd - 6.usd) }",
            "`budget` has to be more than nothing",
        ),
        (
            "pub agent a { timeout = -1.minutes }",
            "`timeout` has to be more than nothing, and this is -1 minute",
        ),
        (
            "pub hook a { on = start, run = \"x\", timeout = 0.seconds }",
            "`timeout` has to be more than nothing",
        ),
        (
            "agent a { budget = 1.usd }\npub const b = a with { budget = -1.usd }",
            "`budget` has to be more than nothing",
        ),
    ] {
        let why = declared(source).unwrap_err();

        assert!(why.contains(wanted), "{source}: {why}");
        assert!(why.starts_with("main.keela:"), "{why}");
    }

    assert!(declared("pub agent a { budget = 0.01.usd, timeout = 1.milliseconds }").is_ok());
}
