//! What an agent may do that a program asks, as the person reads it who agrees to that.

use keela_target::{Block, Description, Grant};
use serde_json::{Value, from_str, from_value, json};

fn desk() -> Description {
    from_str(include_str!("targets/desk.json")).unwrap()
}

/// An agent with these fields, each with its value or with a value and whether it is optional.
fn agent(fields: &[(&str, Value)]) -> Block {
    let fields: Vec<_> =
        fields.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();

    from_value(json!({ "kind": "agent", "name": "fixer", "fields": fields })).unwrap()
}

fn texts(texts: &[&str]) -> Value {
    json!({ "list": texts.iter().map(|text| json!({ "text": text })).collect::<Vec<_>>() })
}

fn inside(kind: &str, name: &str, value: &Value) -> Value {
    json!({ "block": { "kind": kind, "fields": [{ "name": name, "value": value }] } })
}

fn grant(fields: &[(&str, Value)]) -> Grant {
    desk().grant(&agent(fields)).unwrap().unwrap()
}

#[test]
fn an_agent_only_reads_until_it_says_more() {
    let plain = grant(&[
        ("description", json!({ "text": "Fixes" })),
        ("tools", texts(&["read", "edit", "run"])),
        ("allow", inside("allow", "read", &texts(&["notes", "./a/b", "..."]))),
    ]);

    assert_eq!(plain.powers, [""; 0]);
    assert_eq!(plain.does(), "only reads");
    assert!(!plain.runs_commands());

    for outside in ["/etc", "~/.ssh", "$HOME", "a/../../b", "..\\b", "C:/b", "\\\\there\\b"] {
        let grant = grant(&[("allow", inside("allow", "read", &texts(&[outside])))]);

        assert_eq!(grant.does(), format!("only reads, also `{outside}`"));
    }

    let more = grant(&[
        ("desk", inside("desk", "color", &json!({ "text": "red" }))),
        ("allow", inside("allow", "run", &texts(&["make"]))),
    ]);

    assert_eq!(more.does(), "runs `make`, sets `color` to `red`");
    assert!(more.runs_commands());
}

#[test]
fn a_promise_that_is_not_given_counts_for_every_agent() {
    let mut desk = desk();

    assert_eq!(desk.grant_for_others().unwrap().does(), "only reads");

    desk.asks.as_mut().unwrap().stays_inside = false;

    assert_eq!(desk.grant_for_others().unwrap().does(), "only reads, also anything that you can");

    desk.asks.as_mut().unwrap().only_reads = false;

    let others = desk.grant_for_others().unwrap();

    assert_eq!(others.does(), "changes and runs anything, reads anything that you can");
    assert!(others.runs_commands() && others.is_for_others());

    desk.asks = None;

    assert_eq!(desk.grant_for_others(), None);
}

#[test]
fn nothing_is_shown_that_could_mislead() {
    for text in ["a`b", "a\nb", "a\u{1b}[31m", "a\u{202e}b", " ", "", &"a".repeat(200)] {
        let agent = agent(&[("allow", inside("allow", "write", &texts(&[text])))]);
        let mistakes = desk().grant(&agent).unwrap().unwrap_err();

        assert_eq!(mistakes.len(), 1, "{text:?}");
        assert_eq!(mistakes[0].message, "nobody could read this before agreeing to it");
    }

    let hidden = agent(&[("desk", inside("desk", "color", &json!({ "text": "a\u{202e}b" })))]);

    assert!(desk().grant(&hidden).unwrap().is_err());
}

#[test]
fn what_nobody_was_shown_is_found() {
    let shown = grant(&[("allow", inside("allow", "write", &texts(&["src", "docs"])))]);
    let less = grant(&[("allow", inside("allow", "write", &texts(&["docs"])))]);
    let more = grant(&[("allow", inside("allow", "write", &texts(&["docs", "."])))]);

    assert_eq!(less.beyond([&shown].into_iter()), None);
    assert_eq!(more.beyond([&shown].into_iter()).unwrap(), "`fixer` changes `.`");

    // The same on another target is something else.
    let elsewhere = Grant { target: "phone".to_owned(), ..more.clone() };

    assert_eq!(more.beyond([&elsewhere].into_iter()).unwrap(), "`fixer` changes `docs`");

    let gap = Grant { not_held: vec!["`budget`".to_owned()], ..less.clone() };
    let lack = Grant { left_out: vec!["`model`".to_owned()], ..less };

    assert_eq!(gap.beyond([&shown].into_iter()).unwrap(), "`fixer` goes without `budget`");
    assert_eq!(gap.beyond([&shown, &gap].into_iter()), None);
    assert_eq!(lack.beyond([&shown, &gap].into_iter()).unwrap(), "`fixer` goes without `model`");
}

#[test]
fn an_agent_gets_some_time_and_not_more_than_a_day() {
    let asked = |seconds: &str| {
        desk().grant(&agent(&[("timeout", json!({ "duration": seconds }))])).unwrap()
    };

    for seconds in ["0.001", "600", "86400"] {
        assert!(asked(seconds).is_ok(), "{seconds}");
    }

    for seconds in ["0", "-1", "86400.001"] {
        let found = asked(seconds).unwrap_err();

        assert_eq!(found.len(), 1, "{seconds}");
        assert_eq!(found[0].help, "Write another one, as in `timeout = 30.minutes`");

        assert_eq!(
            found[0].message,
            "the `timeout` of an agent that is asked is more than nothing, and at most 1 day"
        );
    }
}
