//! A file that other things share keeps every byte that does not belong to Keela.

use keela_host::shared::{
    Edited, SharedError, add_item, entry, items, print, put_entry, put_section, remove_entry,
    remove_item, remove_section, section,
};

use keela_target::{Format, Value};
use serde_json::{from_value, json};

fn key(key: &str) -> Vec<String> {
    key.split('.').map(str::to_owned).collect()
}

fn value(value: serde_json::Value) -> Value {
    from_value(value).unwrap()
}

/// A server with a secret, which is what most setups add.
fn server() -> Value {
    value(json!({ "map": [
        ["command", { "text": "files \"{}\"" }],
        ["args", { "list": [{ "text": "a" }, { "int": 2 }] }],
        ["env", { "map": [["TOKEN", { "secret": [{ "text": "x-" }, { "secret": "TOKEN" }] }]] }]
    ] }))
}

fn fill(name: &str) -> String {
    format!("<{name}\n\">")
}

fn put(text: &str, format: Format, at: &str) -> Edited {
    put_entry(text, format, &key(at), &server(), &fill).unwrap()
}

const JSON: [&str; 11] = [
    "{}",
    "{}\n",
    "{\n}\n",
    "{\n  \"a\": 1\n}\n",
    "{ \"a\": 1, \"b\": [1, 2] }",
    "{\"a\":1}",
    "{\n\t\"a\": {\n\t\t\"b\": 1\n\t}\n}\n",
    "{\r\n    \"a\": 1,\r\n    \"mcp\": {\r\n        \"b\": {}\r\n    }\r\n}\r\n",
    "// Mine.\n{\n  \"a\": 1, // One.\n  \"mcp\": {\n    \"b\": 1, // Two.\n  }, /* Three. */\n}\n// End.\n",
    "{\n  \"mcp\": {\n    \"b\": 1 // Last.\n  }\n}\n",
    "\u{feff}{\n  \"numbers\": [1.50, 1e400, 123456789012345678901234567890],\n  \"mcp\": {\"b\": \"\\u00e9 // no comment\"}\n}\n",
];

const TOML: [&str; 8] = [
    "",
    "a = 1\n",
    "# Mine.\na = 1 # One.\n\n[mcp.b] # Two.\nx = 1.50\n\n# End.\n",
    "[z]\ny = 1\n\n[a]\nb = 2\n",
    "mcp = { b = { x = 1 } }\n",
    "a = \"\"\"\nlong\n\"\"\"\r\n[mcp.b]\r\nx = 1\r\n",
    "[[hooks.stop]]\nrun = \"a\"\n\n# About b.\n[mcp.b]\nx = 2024-01-01\n",
    "mcp.b.x = 1\nmcp.b.y = 2\n",
];

#[test]
fn what_is_added_can_go_away_without_a_trace() {
    let files = JSON.iter().map(|text| (Format::Json, *text));

    for (format, text) in files.chain(TOML.iter().map(|text| (Format::Toml, *text))) {
        let at = key("mcp.files");
        let Edited { text: with, made } = put(text, format, "mcp.files");

        assert_eq!(
            entry(&with, format, &at, "s").unwrap(),
            Some(print(format, &server(), &fill, "s")),
            "{with}"
        );

        // Again changes nothing.

        assert_eq!(put(&with, format, "mcp.files"), Edited { text: with.clone(), made: 0 });

        let without = remove_entry(&with, format, &at, made).unwrap();

        // An empty object can end on another line than before.
        if text.starts_with("{}") || text == "{\n}\n" {
            assert_eq!(without.split_whitespace().collect::<String>(), "{}", "{with}");
        } else {
            assert_eq!(without, text, "{with}");
        }
    }
}

#[test]
fn an_item_is_added_behind_the_others_and_goes_away_alone() {
    let hook = value(json!({ "map": [["run", { "text": "b" }]] }));

    for (format, text) in [
        (
            Format::Json,
            "{\n  \"hooks\": {\n    \"stop\": [\n      { \"run\": \"a\" }\n    ]\n  }\n}\n",
        ),
        (Format::Json, "{ \"hooks\": { \"stop\": [{ \"run\": \"a\" }] } }"),
        (Format::Json, "{\n  \"a\": 1\n}\n"),
        (Format::Json, "{\n  \"hooks\": {\n    \"stop\": [] }\n}\n"),
        (Format::Toml, "[[hooks.stop]]\nrun = \"a\"\n\n[b]\nc = 1\n"),
        (Format::Toml, "[hooks]\nstop = [{ run = \"a\" }]\n"),
        (Format::Toml, "[hooks]\nstop = [\n    { run = \"a\" }, # One.\n    { run = \"c\" }\n]\n"),
        (Format::Toml, "a = 1\n"),
    ] {
        let at = key("hooks.stop");

        let before = items(text, format, &at, "s").unwrap();
        let Edited { text: with, made } = add_item(text, format, &at, &hook, &fill).unwrap();
        let after = items(&with, format, &at, "s").unwrap();

        assert_eq!(after[..before.len()], before, "{with}");
        assert_eq!(after[before.len()..], [print(format, &hook, &fill, "s")], "{with}");

        let without = remove_item(&with, format, &at, before.len(), made).unwrap();
        let plain = |text: &str| text.split_whitespace().collect::<String>();

        assert_eq!(plain(&without), plain(text), "{with}");
    }
}

#[test]
fn a_change_of_one_entry_leaves_the_others_and_their_comments() {
    let text = "{\n  // Mine.\n  \"a\": 1,\n  \"mcp\": {\n    \"files\": { \"old\": true }, // Files.\n    \"b\": 1\n  }\n}\n";
    let small = value(json!({ "map": [["x", { "bool": true }]] }));
    let found = put_entry(text, Format::Json, &key("mcp.files"), &small, &fill).unwrap();

    assert_eq!(found.text, text.replace("{ \"old\": true }", "{\n      \"x\": true\n    }"));

    let text = "# Mine.\na = 1\n\n# Files.\n[mcp.files] # Here.\nold = true\n\n[mcp.b]\nx = 1\n";
    let found = put_entry(text, Format::Toml, &key("mcp.files"), &small, &fill).unwrap();

    assert_eq!(found.text, text.replace("old", "x"));
}

#[test]
fn removing_the_first_the_last_and_the_only_one_leaves_a_whole_file() {
    let text = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3\n}\n";
    let without = |text: &str, at: &str| remove_entry(text, Format::Json, &key(at), 0).unwrap();

    assert_eq!(without(text, "a"), "{\n  \"b\": 2,\n  \"c\": 3\n}\n");
    assert_eq!(without(text, "b"), "{\n  \"a\": 1,\n  \"c\": 3\n}\n");
    assert_eq!(without(text, "c"), "{\n  \"a\": 1,\n  \"b\": 2\n}\n");
    assert_eq!(without(text, "d"), text);

    assert_eq!(without("{ \"a\": 1, \"b\": 2 }", "a"), "{ \"b\": 2 }");
    assert_eq!(without("{ \"a\": 1, \"b\": 2 }", "b"), "{ \"a\": 1 }");
    assert_eq!(without("{\"a\":1,\"b\":2}", "b"), "{\"a\":1}");
    assert_eq!(without("{\"a\":1 /* x */, \"b\":2}", "a"), "{ /* x */ \"b\":2}");

    // A comment above it is of somebody.
    let toml = "# Mine.\n[a]\nx = 1\n\n[b]\ny = 1\n";

    assert_eq!(remove_entry(toml, Format::Toml, &key("a"), 0).unwrap(), "\n[b]\ny = 1\n# Mine.\n");
}

#[test]
fn tables_of_somebody_else_stay_also_when_they_are_empty() {
    let text = "{\n  \"mcp\": {}\n}\n";
    let Edited { text: with, made } = put(text, Format::Json, "mcp.files");

    assert_eq!(made, 0);

    let without = remove_entry(&with, Format::Json, &key("mcp.files"), made).unwrap();

    assert!(without.contains("\"mcp\""), "{without}");

    // What Keela made stays as well when somebody uses it now.
    let Edited { text: with, made } = put("{}", Format::Json, "mcp.files");
    let mine = put_entry(&with, Format::Json, &key("mcp.b"), &value(json!({ "int": 1 })), &fill);
    let without = remove_entry(&mine.unwrap().text, Format::Json, &key("mcp.files"), made).unwrap();

    assert_eq!(without.split_whitespace().collect::<String>(), r#"{"mcp":{"b":1}}"#);
}

#[test]
fn a_file_that_is_broken_or_different_is_not_changed() {
    let at = |text: &str, format| match put_entry(text, format, &key("mcp.files"), &server(), &fill)
    {
        Ok(found) => panic!("{}", found.text),
        Err(error) => error.to_string(),
    };

    for (text, message) in [
        ("{\n  \"a\": 1\n  \"b\": 2\n}", "line 3, column 3: a comma or the end has to be here"),
        ("{ \"a\": }", "line 1, column 8: a value has to be here"),
        ("{ \"a\": 1", "line 1, column 9: a comma or the end has to be here"),
        ("{ \"a\": 1 } x", "line 1, column 12: nothing can follow the value of the file"),
        ("{ \"a\": 1, \"a\": 2 }", "line 1, column 11: this name is there twice"),
        ("{ a: 1 }", "line 1, column 3: a name in quotes has to be here"),
        ("{ \"a\" 1 }", "line 1, column 7: a colon has to be here"),
        ("{ \"a: 1 }", "line 1, column 3: this text has no end"),
        ("{ /* }", "line 1, column 3: this comment has no end"),
        ("[]", "the file has a value where names have to be"),
        ("{ \"mcp\": 1 }", "`mcp` has a value where names have to be"),
    ] {
        assert_eq!(at(text, Format::Json), message, "{text}");
    }

    assert!(at("a = 1\nb = hunter22\n", Format::Toml).starts_with("line 2, column 5: "));

    assert!(!at("a = 1\nb = hunter22\n", Format::Toml).contains("hunter22"));
    assert_eq!(at("mcp = 1\n", Format::Toml), "`mcp` has a value where names have to be");

    let deep = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));

    assert!(at(&deep, Format::Json).ends_with("too many values are inside of each other"));

    for (text, format) in [("{ \"a\": 1 }", Format::Json), ("a = 1\n", Format::Toml)] {
        let found = add_item(text, format, &key("a"), &value(json!({ "int": 1 })), &fill);

        assert_eq!(found, Err(SharedError::NoList("a".to_owned())));
    }
}

#[test]
fn a_checksum_is_for_what_a_file_says_and_not_for_its_looks() {
    let of = |text: &str| entry(text, Format::Json, &key("a"), "s").unwrap().unwrap();

    assert_eq!(
        of(r#"{"a":{"x":1,"y":[true]}}"#),
        of("{ \"a\": { \"y\": [ true ], /**/ \"x\": 1 } }")
    );

    assert_ne!(of(r#"{"a":"1"}"#), of(r#"{"a":1}"#));
    assert_ne!(of(r#"{"a":["1","2"]}"#), of(r#"{"a":["12"]}"#));
    assert_ne!(of(r#"{"a":[]}"#), of(r#"{"a":{}}"#));

    // Nobody can look one up in a list.
    let other = entry(r#"{"a":1}"#, Format::Json, &key("a"), "other").unwrap().unwrap();

    assert_ne!(of(r#"{"a":1}"#), other);
}

#[test]
fn a_section_has_marks_and_everything_around_it_stays() {
    for text in ["", "# Mine\n", "# Mine\n\n", "# Mine\r\n\r\nText.\r\n"] {
        let with = put_section(text, "keela", "One.\n\nTwo.").unwrap();

        assert!(with.starts_with(text), "{with}");
        assert_eq!(section(&with, "keela").unwrap().unwrap().replace('\r', ""), "One.\n\nTwo.\n");
        assert_eq!(section(&with, "other").unwrap(), None);
        assert_eq!(put_section(&with, "keela", "One.\n\nTwo.").unwrap(), with);

        let changed = put_section(&format!("{with}After.\n"), "keela", "Three.").unwrap();

        assert!(changed.ends_with("After.\n") && !changed.contains("One."), "{changed}");
        assert_eq!(remove_section(&with, "keela").unwrap(), text);
        assert_eq!(with.contains('\r'), text.contains('\r'));
        assert!(!with.replace("\r\n", "").contains('\r'));
    }

    assert_eq!(remove_section(&put_section("Mine", "a", "b").unwrap(), "a").unwrap(), "Mine\n");

    let one = put_section("", "a", "b").unwrap();
    let half = one.replace("<!-- keela end a -->\n", "");

    for text in [half, one.repeat(2)] {
        assert_eq!(put_section(&text, "a", "c"), Err(SharedError::Marks("a".to_owned())));
        assert_eq!(remove_section(&text, "a"), Err(SharedError::Marks("a".to_owned())));
    }
}

/// Files of people are broken in every way, and none of them may stop Keela or lose something.
#[test]
fn no_file_breaks_the_editor() {
    let mut random: u64 = 7;

    let mut next = |most: usize| {
        random =
            random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);

        (random >> 33) as usize % most
    };

    let pieces = [
        "{", "}", "[", "]", ",", ":", "\"", "\\", "\n", "\r\n", "//", "/*", "#", "=", ".", " ",
        "é", "0",
    ];

    let files = JSON.iter().map(|text| (Format::Json, *text));
    let files: Vec<_> = files.chain(TOML.iter().map(|text| (Format::Toml, *text))).collect();
    let at = key("mcp.files");
    let print = |format| print(format, &server(), &fill, "s");
    let mut taken = 0;

    for _ in 0..20_000 {
        let (format, text) = files[next(files.len())];
        let mut letters: Vec<_> = text.chars().map(String::from).collect();

        for _ in 0..=next(3) {
            let place = next(letters.len() + 1);

            if next(2) == 0 && place < letters.len() {
                letters.remove(place);
            } else {
                letters.insert(place, pieces[next(pieces.len())].to_owned());
            }
        }

        let text = letters.concat();
        let Ok(found) = put_entry(&text, format, &at, &server(), &fill) else { continue };

        taken += 1;

        assert_eq!(entry(&found.text, format, &at, "s").unwrap(), Some(print(format)), "{text:?}");

        let without = remove_entry(&found.text, format, &at, found.made).unwrap();
        let of = |text: &str| text.split_whitespace().collect::<String>();

        // The one that was there before is gone, too.
        if entry(&text, format, &at, "s").unwrap().is_none() {
            // A file without any value has an empty one now.
            let is_same = of(&without) == of(&text) || of(&without) == format!("{}{{}}", of(&text));

            assert!(is_same, "{text:?}\n{}\n{without}", found.text);
        }
    }

    assert!(taken > 1_000, "{taken}");
}
