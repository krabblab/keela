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
  time = 1.5.minutes
  desk { turns = 3, color = "red" }
}
"#,
    );

    assert_eq!(
        told[0]["fields"],
        json!([
            { "name": "budget", "value": { "usd": "0.1" } },
            { "name": "time", "value": { "duration": "90" } },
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
