//! What a setup says as source is what it was before.

use std::collections::HashMap;

use keela_syntax::{Source, format};
use keela_target::{Block, Description, is_faithful, samples, source};
use keela_types::{Project, checked, is_taken};
use serde_json::{Value, from_value, json};

fn desk() -> Description {
    serde_json::from_str(include_str!("../../keela-target/tests/targets/desk.json")).unwrap()
}

/// Writes blocks, lays them out, and works out what the result declares.
fn read_back(blocks: &[Block]) -> (String, Vec<Block>) {
    let desk = desk();
    let text = source(blocks, &desk.name, |name| is_taken(name) || name == desk.name);
    let text = format(&Source::new("main.keela", text.as_str()).unwrap()).expect(&text);

    let files = HashMap::from([("main".to_owned(), text.clone())]);
    let project = Project::load(&files, "main").unwrap().for_targets(vec![desk]);

    let checked = checked(&project).unwrap_or_else(|problems| {
        panic!("{}\n{text}", problems.iter().map(|one| project.describe(one)).collect::<String>())
    });

    let setup = match keela_compiler::setup(&checked).unwrap() {
        Ok(setup) => setup,
        Err(problem) => panic!("{}\n{text}", project.describe(&problem)),
    };

    let (mistakes, _) = setup.verify(project.targets());

    assert!(mistakes.is_empty(), "{}\n{text}", project.describe(&mistakes[0]));

    (text, setup.blocks)
}

fn assert_same(blocks: &[Block]) {
    let (text, found) = read_back(blocks);

    assert!(is_faithful(blocks, &found) && found.len() == blocks.len(), "{blocks:#?}\n{text}");
}

fn blocks(blocks: Value) -> Vec<Block> {
    from_value(blocks).unwrap()
}

fn agent(name: &str, instructions: &str) -> Value {
    let field = json!({ "name": "instructions", "value": { "text": instructions } });

    json!({ "kind": "agent", "name": name, "fields": [field] })
}

#[test]
fn everything_that_a_target_has_comes_back() {
    for sample in samples(&desk()) {
        assert_same(&sample);
    }
}

#[test]
fn every_text_comes_back() {
    for text in [
        "",
        " ",
        "one\ntwo",
        "ends\n",
        "\n",
        "\n\n  far in\n\tand a tab \n",
        "  all\n  lines\n",
        "\"\"\"\n\"\"\"",
        "a\\\"b\n\\\"\"\"\"\"",
        "{name} \\n \\ \"quoted\"",
        "{name}\n\\n \"\"\"\"",
        "back\r\nhome\r",
        "\u{202e}hidden\u{200b}\u{0}",
        "\u{202e}hidden\nin lines",
        "🦀 è 漢字",
        "// no comment\n// none either",
    ] {
        assert_same(&blocks(json!([agent("a", text)])));
    }
}

#[test]
fn every_name_comes_back() {
    let names = [
        "code-reviewer",
        "Reviewer2",
        "2nd",
        "if",
        "read",
        "desk",
        "some",
        "print",
        "files",
        "code_reviewer",
        "agent",
        "constant",
        "A",
    ];

    assert_same(&blocks(names.map(|name| agent(name, "b")).into()));
}

/// A word in the source becomes another name for a skill, so only a name in quotes can say some of these.
#[test]
fn every_name_of_a_skill_comes_back() {
    for name in ["a-b", "a_b", "A-b", "aB", "a--b", "a-", "read", "2nd"] {
        let skill = json!({ "kind": "skill", "name": name, "fields": [
            { "name": "description", "value": { "text": "d" } },
            { "name": "instructions", "value": { "text": "i" } },
        ] });

        let all = blocks(json!([skill]));

        assert_same(&all);

        assert_eq!(read_back(&all).1[0].name, name);
    }
}

#[test]
fn a_block_that_many_share_is_there_once() {
    let hook = json!({ "block": { "kind": "hook", "name": "tidy", "fields": [
        { "name": "on", "value": { "text": "finish" } },
        { "name": "run", "value": { "text": "cargo fmt" } }
    ] } });

    let with_hook = |name| {
        let field = json!({ "name": "hooks", "value": { "list": [hook] } });

        json!({ "kind": "agent", "name": name, "fields": [field] })
    };

    let (text, _) = read_back(&blocks(json!([with_hook("one"), with_hook("tidy")])));

    let wanted = r#"hook tidy {
  on = finish
  run = "cargo fmt"
}

pub agent one {
  targets = [desk]
  hooks = [tidy]
}

pub const tidy_agent = agent "tidy" {
  targets = [desk]
  hooks = [tidy]
}
"#;

    assert_eq!(text, wanted);
}

#[test]
fn secrets_and_amounts_come_back() {
    assert_same(&blocks(json!([{ "kind": "agent", "name": "a", "fields": [
        { "name": "hooks", "value": { "list": [{ "block": { "kind": "hook", "name": "h", "fields": [
            { "name": "on", "value": { "text": "finish" } },
            { "name": "run", "value": { "text": "h" } },
            { "name": "timeout", "value": { "duration": "0.5" } }
        ] } }] } },
        { "name": "mcp", "value": { "list": [{ "block": { "kind": "mcp", "name": "m", "fields": [
            { "name": "run", "value": { "list": [{ "text": "m" }] } },
            { "name": "environment", "value": { "map": [
                ["KEY", { "secret": [{ "secret": "KEY" }] }],
                ["LONG", { "secret": [{ "text": "a {\"b\"}\n" }, { "secret": "ONE" }, { "secret": "TWO" }] }],
                ["PLAIN", { "text": "c" }]
            ] } }
        ] } }] } }
    ] }])));
}

#[test]
fn a_block_that_another_one_has_is_still_offered() {
    let helper = json!({ "kind": "agent", "name": "helper", "fields": [
        { "name": "instructions", "value": { "text": "Help." } }] });

    let lead = json!({ "kind": "agent", "name": "lead", "fields": [
        { "name": "agents", "value": { "list": [{ "block": helper }] } }] });

    let both = blocks(json!([lead, helper]));

    assert_same(&both);

    assert!(read_back(&both).0.contains("pub agent helper {\n  targets = [desk]"));
}

#[test]
fn a_word_that_is_more_than_a_word_is_noticed() {
    let with = |tool: &str| {
        blocks(json!([{ "kind": "agent", "name": "a", "fields": [
            { "name": "tools", "value": { "list": [{ "text": tool }] } }] }]))
    };

    let before = with("read // more\n, run");
    let (_, after) = read_back(&before);

    assert!(!is_faithful(&before, &after));
    assert!(is_faithful(&with("read"), &with("read")));
}

#[test]
fn a_setup_that_says_the_same_in_another_form_is_the_same() {
    let before = blocks(json!([{ "kind": "mcp", "name": "m", "fields": [
        { "name": "run", "value": { "list": [{ "text": "m" }] } },
        { "name": "environment", "value": { "map": [
            ["B", { "secret": [{ "secret": "B" }, { "text": "" }] }],
            ["A", { "secret": [{ "secret": "X" }, { "text": "-" }, { "text": "-" }, { "secret": "Y" }] }]
        ] } }
    ] }]));

    assert_same(&before);
}
