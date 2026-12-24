//! What an agent may do that a program asks, as the person reads it who agrees to that.

use keela_target::{Block, Description, Feature, Grant, quoted};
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

fn feature(of: &str, field: &str) -> Feature {
    Feature { of: of.to_owned(), field: field.to_owned(), words: None }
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
    assert_eq!(plain.does("`/shop`"), "reads everything in `/shop`");
    assert_eq!(plain.is_limited(), ["has only the tools `read`, `edit`, `run`"]);
    assert!(!plain.runs_commands());

    for outside in
        ["/etc", "~/.ssh", "$HOME", "a/../../b", "..\\b", "C:/b", "%USERPROFILE%/x", "\\\\there\\b"]
    {
        let grant = grant(&[("allow", inside("allow", "read", &texts(&[outside])))]);

        assert_eq!(grant.does("`/shop`"), format!("reads everything in `/shop` and `{outside}`"));
    }

    let more = grant(&[
        ("desk", inside("desk", "color", &json!({ "text": "red" }))),
        ("allow", inside("allow", "run", &texts(&["make"]))),
    ]);

    assert_eq!(
        more.does("`/shop`"),
        "runs `make`, sets `color` to `red`, reads everything in `/shop`"
    );

    assert!(more.runs_commands());
}

#[test]
fn a_promise_that_is_not_given_counts_for_every_agent() {
    let mut desk = desk();

    assert_eq!(desk.grant_for_others().unwrap().does("it"), "reads everything in it");

    desk.asks.as_mut().unwrap().stays_inside = false;

    assert_eq!(desk.grant_for_others().unwrap().does("it"), "reads anything that you can");

    desk.asks.as_mut().unwrap().only_reads = false;

    let others = desk.grant_for_others().unwrap();

    assert_eq!(others.does("it"), "changes and runs anything, reads anything that you can");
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

    let refusal = agent(&[("deny", inside("deny", "run", &texts(&["a`b"])))]);
    let mut held = desk();

    held.asks.as_mut().unwrap().features.push(feature("agent.deny", "run"));

    assert!(held.grant(&refusal).unwrap().is_err());

    let odd = grant(&[("allow", inside("allow", "write", &texts(&["\u{455}r\u{441}"])))]);

    assert_eq!(
        odd.powers,
        ["changes `\u{455}r\u{441}` (with U+0441, U+0455, which can look like other letters)"]
    );

    assert_eq!(quoted("src"), "`src`");
    assert!(quoted("\u{430}\u{431}\u{432}\u{433}").contains("U+0430, U+0431, U+0432, and others,"));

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

    assert_eq!(more.beyond([&elsewhere].into_iter()).unwrap(), "`fixer` is asked");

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

/// Somebody who agreed to one agent did not agree to the same one with less that holds it.
#[test]
fn an_agent_without_a_limit_that_was_shown_is_another_one() {
    let mut desk = desk();

    let asks = desk.asks.as_mut().unwrap();

    asks.features.retain(|feature| feature.of == "agent.allow");

    asks.features.extend(
        [("agent", "tools"), ("agent", "budget"), ("agent.deny", "run"), ("agent.confirm", "run")]
            .map(|(of, field)| feature(of, field)),
    );

    asks.options = vec!["turns".to_owned()];
    asks.limits = vec!["turns".to_owned()];

    desk.options.push(
        from_value(json!({ "of": "agent", "name": "turns", "takes": "int", "note": "x" })).unwrap(),
    );

    let with = |change: &str, value: Option<Value>| {
        let mut fields = vec![
            ("tools", texts(&["read", "run"])),
            ("budget", json!({ "usd": "1.5" })),
            ("allow", inside("allow", "run", &texts(&["git"]))),
            ("deny", inside("deny", "run", &texts(&["git push"]))),
            ("confirm", inside("confirm", "run", &texts(&["git tag"]))),
            ("desk", inside("desk", "turns", &json!({ "int": 3 }))),
        ];

        let place = fields.iter().position(|(name, _)| *name == change);

        match (place, value) {
            (Some(place), Some(value)) => fields[place].1 = value,

            (Some(place), None) => {
                fields.remove(place);
            }

            _ => {}
        }

        desk.grant(&agent(&fields)).unwrap().unwrap()
    };

    let shown = with("", None);

    assert_eq!(
        shown.is_limited(),
        [
            "has only the tools `read`, `run`",
            "costs at most 1.5 USD each time",
            "never runs `git push`",
            "never runs `git tag`"
        ]
    );

    let others = desk.grant_for_others().unwrap();
    let beyond = |grant: &Grant| grant.beyond([&shown, &others].into_iter());

    for (change, value) in [
        ("", json!(null)),
        ("tools", texts(&["read"])),
        ("tools", texts(&[])),
        ("budget", json!({ "usd": "1.50" })),
        ("budget", json!({ "usd": "0.2" })),
        ("deny", inside("deny", "run", &texts(&["git reset", "git push"]))),
    ] {
        assert_eq!(beyond(&with(change, Some(value))), None, "{change}");
    }

    for (change, value, wanted) in [
        ("tools", None, "tools"),
        ("tools", Some(texts(&["read", "edit"])), "tools"),
        ("budget", None, "budget"),
        ("budget", Some(json!({ "usd": "1000" })), "budget"),
        ("deny", None, "deny.run"),
        ("deny", Some(inside("deny", "run", &texts(&["git reset"]))), "deny.run"),
        ("confirm", None, "confirm.run"),
        ("desk", None, "turns"),
    ] {
        let wanted = format!("`fixer` has a looser `{wanted}`");

        assert_eq!(beyond(&with(change, value)).unwrap(), wanted);
    }

    // What two agents may do together was shown for none.
    let one = grant(&[("allow", inside("allow", "run", &texts(&["git"])))]);

    let other = grant(&[("allow", inside("allow", "read", &texts(&["../more"])))]);
    let both = Grant { powers: [&one.powers[..], &other.powers].concat(), ..one.clone() };

    assert_eq!(both.beyond([&one, &other].into_iter()).unwrap(), "`fixer` reads `../more`");
}

/// An option can count things, and less than one of them is no limit for some agents.
#[test]
fn an_option_that_is_a_limit_is_more_than_nothing() {
    let mut desk = desk();
    let asks = desk.asks.as_mut().unwrap();

    asks.options = vec!["turns".to_owned()];
    asks.limits = vec!["turns".to_owned()];

    desk.options.push(
        from_value(json!({ "of": "agent", "name": "turns", "takes": "int", "note": "x" })).unwrap(),
    );

    let with = |turns: i32| agent(&[("desk", inside("desk", "turns", &json!({ "int": turns })))]);

    for turns in [0, -1] {
        let mistakes = desk.grant(&with(turns)).unwrap().unwrap_err();

        assert_eq!(mistakes[0].message, "`turns` is a limit, so it has to be more than nothing");
    }

    assert!(desk.grant(&with(1)).unwrap().is_ok());

    desk.asks.as_mut().unwrap().limits.clear();

    assert!(desk.grant(&with(-1)).unwrap().is_ok());
}

#[test]
fn too_many_entries_are_refused() {
    let mut desk = desk();

    desk.asks.as_mut().unwrap().features.push(feature("agent.deny", "run"));

    let with = |count: usize| {
        let entries: Vec<_> = (0..count).map(|number| number.to_string()).collect();
        let entries: Vec<_> = entries.iter().map(String::as_str).collect();

        agent(&[("deny", inside("deny", "run", &texts(&entries)))])
    };

    let mistakes = desk.grant(&with(400)).unwrap().unwrap_err();

    assert_eq!(mistakes.len(), 1);
    assert!(mistakes[0].message.contains("400 entries limit this agent"));
    assert!(desk.grant(&with(30)).unwrap().is_ok());
}
