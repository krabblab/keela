//! A file that other things share keeps every byte that does not belong to Keela.

use keela_host::shared::{
    Edited, SharedError, add_item, entry, items, print, print_section, put_entry, put_section,
    remove_empty, remove_entry, remove_item, remove_section, section,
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

/// Takes away what was made around something, once that is gone.
fn tidy(text: String, format: Format, made: &[Vec<String>]) -> String {
    made.iter()
        .rev()
        .fold(text, |text, key| remove_empty(&text, format, key).unwrap().unwrap_or(text))
}

/// Whether two files differ only in blanks. A JSON file without any value is an empty object later.
fn is_alike(before: &str, after: &str, format: Format) -> bool {
    let plain = |text: &str| text.split_whitespace().collect::<String>();

    let (before, after) = (plain(before), plain(after));

    before == after || (format == Format::Json && after == format!("{before}{{}}"))
}

/// Compares a file with what it is after something came and went.
fn assert_back(text: &str, with: &str, without: &str, format: Format) {
    // An empty object can end on another line than before.
    if format == Format::Json && without.contains("{\n}") && is_alike(text, without, format) {
        return;
    }

    let line = if text.contains("\r\n") { "\r\n" } else { "\n" };

    // A new table begins on a new line, so the last line has an end now.
    if format == Format::Toml && without == format!("{text}{line}") && !text.ends_with('\n') {
        return;
    }

    assert_eq!(without, text, "{with}");
}

const JSON: [&str; 12] = [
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
    "{\n  \"a\": 1 // x\u{a0}\n}\n",
    "\u{feff}{\n  \"numbers\": [1.50, 1e400, 123456789012345678901234567890],\n  \"mcp\": {\"b\": \"\\u00e9 // no comment\"}\n}\n",
];

const TOML: [&str; 14] = [
    "",
    "a = 1\n",
    "# Mine.\na = 1 # One.\n\n[mcp.b] # Two.\nx = 1.50\n\n# End.\n",
    "[z]\ny = 1\n\n[a]\nb = 2\n",
    "mcp = { b = { x = 1 } }\n",
    "a = \"\"\"\nlong\n\"\"\"\r\n[mcp.b]\r\nx = 1\r\n",
    "[[hooks.stop]]\nrun = \"a\"\n\n# About b.\n[mcp.b]\nx = 2024-01-01\n",
    "mcp.b.x = 1\nmcp.b.y = 2\n",
    "\u{feff}a = 1",
    "a.x = 1\nb = 2\na.y = 3\n",
    "# Mine.\n\n[mcp] # Three.\n# Four.\n\n[b]\nc = 1\n",
    "[mcp]\nb = 1\n\n[mcp.c]\nd = [\n  1, # One.\n  2, # Two.\n]\n",
    "\"mcp\" . 'b' = '''it''' # Mine.\n[ \"a.b\" ]\nc = \"\"\"x\"\"\"\"\"\n",
    "x = { }\nt = 1979-05-27 07:32:00 # Then.\nmcp = {}\n",
];

const YAML: [&str; 23] = [
    "",
    "\u{feff}",
    "\u{feff}a: 1\n",
    "# Mine.\n",
    "# Mine.",
    "a: 1",
    "a: 1\n\n",
    "\u{feff}a: 1\r\nmcp:\r\n  b: 1\r\nc: 2\r\n",
    "---\na: 1  # One.\n",
    "mcp: {}\na: 1\n",
    "mcp: {}  # Mine.\n",
    "mcp:\n  b: 1  # Two.\n  # Three.\n\nc: 3\n",
    "mcp:\n    b:\n        x: |+\n            long\n\n\nc: 3\n",
    "mcp:\n  b: >-\n    long\n    text\n# End.\n",
    "mcp: { b: 1, 'c': [x, y] }\n",
    "{ a: 1 }\n",
    "{mcp: {}, a: 1}\n",
    "mcp: {\n  b: 1, # One.\n  c: 2 # Two.\n}\n",
    "mcp:\n  b: 1",
    "l:\n- a: 1\n  b: 2\n- - x\n  - y\nmcp:\n  \"files \": no\n",
    "url: http://a.b/c#d\ntext: one\n  two\n\n  three\nmcp:\n  b: \"x \\\n    y\"\n",
    "# About mcp.\nmcp:  # Here.\n  # First.\n  b: 1\n",
    "a: 1\n\n# Off for now.\n# mcp:\n#   files: 1\n",
];

#[test]
fn what_is_added_can_go_away_without_a_trace() {
    let files = JSON.iter().map(|text| (Format::Json, *text));
    let files = files.chain(YAML.iter().map(|text| (Format::Yaml, *text)));

    for (format, text) in files.chain(TOML.iter().map(|text| (Format::Toml, *text))) {
        let at = key("mcp.files");
        let Edited { text: with, made } = put(text, format, "mcp.files");

        assert_eq!(
            entry(&with, format, &at, "s").unwrap(),
            Some(print(format, &server(), &fill, "s")),
            "{with}"
        );

        // Again changes nothing.

        assert_eq!(put(&with, format, "mcp.files"), Edited { text: with.clone(), made: vec![] });

        let without = remove_entry(&with, format, &at).unwrap();

        assert_back(text, &with, &tidy(without, format, &made), format);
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
        (Format::Toml, "[[hooks.stop]]\nrun = \"a\"\n\n[b]\nc = 1\n"),
        (Format::Toml, "# B.\n[[hooks.stop]] # C.\nrun = \"a\"\n[hooks.stop.x]\ny = 1\n# D.\n"),
        (Format::Toml, "[hooks]\nstop = [{ run = \"a\" }]\n"),
        (
            Format::Toml,
            "[hooks]\nstop = [\n    { run = \"a\" }, # One.\n    { run = \"c\" } # Two.\n]\n",
        ),
        (Format::Toml, "[hooks]\nstop = [\n    1, # One.\n    2, # Two.\n]\n"),
        (Format::Toml, "[hooks]\nstop = []\n"),
        (Format::Toml, "a = 1\n"),
        (Format::Yaml, "hooks:\n  stop:\n    - run: a # One.\n    # Two.\nb: 1\n"),
        (Format::Yaml, "hooks:\n  stop:\n  - run: a\n    x: y\n  - 2 # Two.\n  on: 1"),
        (Format::Yaml, "hooks: { stop: [{ run: a }] }\n"),
        (Format::Yaml, "hooks:\n  stop: [\n    1, # One.\n    2 # Two.\n  ]\n"),
        (Format::Yaml, "hooks:\n  stop: []\n"),
        (Format::Yaml, "a: 1\n"),
    ] {
        let at = key("hooks.stop");

        let before = items(text, format, &at, "s").unwrap();
        let Edited { text: with, made } = add_item(text, format, &at, &hook, &fill).unwrap();
        let after = items(&with, format, &at, "s").unwrap();

        assert_eq!(after[..before.len()], before, "{with}");
        assert_eq!(after[before.len()..], [print(format, &hook, &fill, "s")], "{with}");

        let without = remove_item(&with, format, &at, before.len()).unwrap();

        assert_back(text, &with, &tidy(without, format, &made), format);

        // One of somebody else goes away without the comments of the others.
        if !before.is_empty() {
            let without = remove_item(&with, format, &at, 0).unwrap();

            assert_eq!(items(&without, format, &at, "s").unwrap(), after[1..], "{with}");
            assert_eq!(without.matches('#').count(), text.matches('#').count(), "{without}");
        }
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
fn removing_one_leaves_the_others_and_every_comment() {
    let text = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3\n}\n";
    let without = |text: &str, at: &str| remove_entry(text, Format::Json, &key(at)).unwrap();

    assert_eq!(without(text, "a"), "{\n  \"b\": 2,\n  \"c\": 3\n}\n");
    assert_eq!(without(text, "b"), "{\n  \"a\": 1,\n  \"c\": 3\n}\n");
    assert_eq!(without(text, "c"), "{\n  \"a\": 1,\n  \"b\": 2\n}\n");
    assert_eq!(without(text, "d"), text);

    assert_eq!(without("{ \"a\": 1, \"b\": 2 }", "a"), "{ \"b\": 2 }");
    assert_eq!(without("{ \"a\": 1, \"b\": 2 }", "b"), "{ \"a\": 1 }");
    assert_eq!(without("{\"a\":1,\"b\":2}", "b"), "{\"a\":1}");
    assert_eq!(without("{\"a\":1 /* x */, \"b\":2}", "a"), "{ /* x */ \"b\":2}");

    let without = |text: &str, at: &str| remove_entry(text, Format::Toml, &key(at)).unwrap();

    for (text, at, rest) in [
        ("# Mine.\n[a]\nx = 1\n\n[b]\ny = 1\n", "a", "# Mine.\n\n[b]\ny = 1\n"),
        ("# Mine.\na.x = 1\n", "a", "# Mine.\n"),
        ("# Mine.\n[[a]]\nx = 1\n[a.b]\ny = 1\n", "a", "# Mine.\n"),
        ("a = 1 # Mine.\nb = 2\n", "a", " # Mine.\nb = 2\n"),
        ("a = 1\n\nb = 2\n\nc = 3", "b", "a = 1\n\nc = 3"),
        ("a = { b = 1, c = 2 }", "a.b", "a = { c = 2 }"),
        ("a = 1", "b", "a = 1"),
        ("[a.b]\nx = 1\n[c]\n[a.d]\n[a]\ny = 1\n", "a", "[c]\n"),
    ] {
        assert_eq!(without(text, at), rest, "{text}");
    }
}

#[test]
fn another_kind_of_value_takes_the_place_and_leaves_the_comments() {
    let number = value(json!({ "int": 1 }));

    let small = value(json!({ "map": [["x", { "int": 1 }]] }));

    for (text, value, wanted) in [
        ("# C.\n[k] # D.\nx = 2\n", &number, "# C.\n # D.\n\nk = 1\n"),
        ("a = 1\nk = 2 # D.\n", &small, "a = 1\nk = { x = 1 } # D.\n"),
        ("k.y = 2\n# C.\nk.z = 3\n", &small, "k = { x = 1 }\n# C.\n"),
        ("[k.y]\nz = 1\n\n[b]\n", &small, "[k]\nx = 1\n\n[b]\n"),
        ("[k]\n[b]\n[k.y]\nz = 1\n", &small, "[k]\nx = 1\n[b]\n"),
        ("[[k]]\ny = 1\n", &small, "[k]\nx = 1\n"),
        ("a = { k = [1], b = 2 }\n", &number, "a = { k = [1], b = 2 }\nk = 1\n"),
    ] {
        let found = put_entry(text, Format::Toml, &key("k"), value, &fill).unwrap();

        assert_eq!(found.text, wanted, "{text}");
    }
}

#[test]
fn a_new_value_goes_where_nothing_changes_its_meaning() {
    let number = value(json!({ "int": 1 }));

    for (text, at, wanted) in [
        // The table is only there through another one, and gets no name that would stay.
        ("[a.b]\nx = 1\n", "a.f", "a.f = 1\n\n[a.b]\nx = 1\n"),
        ("#:schema x\n\n[z]\na = 1\n", "m", "#:schema x\n\nm = 1\n\n[z]\na = 1\n"),
        ("\u{feff}# Z.\n[z]\na = 1\n", "m", "\u{feff}m = 1\n\n# Z.\n[z]\na = 1\n"),
        ("# Mine.", "m", "# Mine.\n\nm = 1\n"),
        ("# Mine.\r\n\r\n[z]\r\n", "m", "# Mine.\r\n\r\nm = 1\r\n\r\n[z]\r\n"),
    ] {
        let found = put_entry(text, Format::Toml, &key(at), &number, &fill).unwrap();

        assert_eq!(found.text, wanted, "{text}");

        let without = remove_entry(&found.text, Format::Toml, &key(at)).unwrap();

        assert_back(text, wanted, &tidy(without, Format::Toml, &found.made), Format::Toml);
    }

    let item = value(json!({ "map": [["r", { "int": 2 }]] }));

    for (text, wanted) in [
        ("[[s]]\nr = 1\n# q = 1\n\n[b]\n", "[[s]]\nr = 1\n# q = 1\n\n[[s]]\nr = 2\n\n[b]\n"),
        ("[[s]]\nr = 1\n# B.\n[b]\n", "[[s]]\nr = 1\n[[s]]\nr = 2\n# B.\n[b]\n"),
    ] {
        assert_eq!(add_item(text, Format::Toml, &key("s"), &item, &fill).unwrap().text, wanted);
    }
}

#[test]
fn a_file_that_cannot_hold_an_entry_is_refused() {
    let at = |text: &str, at: &str| {
        put_entry(text, Format::Toml, &key(at), &server(), &fill).unwrap_err().to_string()
    };

    // It is in a table on one line, under a key with a dot, so there is no place for it alone.
    let found = at("mcp = { files.x = 1 }\n", "mcp.files");

    assert!(found.starts_with("`mcp.files` cannot be changed without"), "{found}");

    let found = at("[[mcp]]\nx = 1\n", "mcp.files");

    assert!(found.starts_with("`mcp` has a value where names have to be"), "{found}");

    let number = value(json!({ "int": 1 }));
    let found = add_item("[[l]]\nx = 1\n", Format::Toml, &key("l"), &number, &fill);

    assert_eq!(
        found.unwrap_err().to_string(),
        "`l` is a list of tables, so only a table can be added to it"
    );
}

#[test]
fn tables_of_somebody_else_stay_also_when_they_are_empty() {
    let at = key("mcp.files");
    let Edited { text: with, made } = put("{\n  \"mcp\": {}\n}\n", Format::Json, "mcp.files");

    assert!(made.is_empty());
    assert!(remove_entry(&with, Format::Json, &at).unwrap().contains("\"mcp\""));

    // What Keela made stays as well when somebody uses it now, also for a comment.
    let Edited { text: with, made } = put("{}", Format::Json, "mcp.files");

    assert_eq!(made, [["mcp"]]);

    let without = remove_entry(&with, Format::Json, &at).unwrap();
    let noted = without.replace("\"mcp\": {", "\"mcp\": { /* Mine. */");

    assert_ne!(noted, without);
    assert_eq!(remove_empty(&noted, Format::Json, &made[0]).unwrap(), None);
    assert_eq!(remove_empty(&with, Format::Json, &made[0]).unwrap(), None);
    assert_ne!(remove_empty(&without, Format::Json, &made[0]).unwrap(), None);

    for (text, format, is_empty) in [
        ("{\n}\n", Format::Json, true),
        ("", Format::Json, true),
        ("// Mine.\n{}", Format::Json, false),
        ("\n", Format::Toml, true),
        ("# Mine.\n", Format::Toml, false),
        ("a = 1\n", Format::Toml, false),
    ] {
        assert_eq!(remove_empty(text, format, &[]).unwrap().is_some(), is_empty, "{text:?}");
    }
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
        let found = at(text, Format::Json);

        assert!(found.starts_with(message), "{text}: {found}");
    }

    assert!(at("a = 1\nb = hunter22\n", Format::Toml).starts_with("line 2, column 5: "));

    assert!(!at("a = 1\nb = hunter22\n", Format::Toml).contains("hunter22"));
    assert!(at("mcp = 1\n", Format::Toml).starts_with("`mcp` has a value where names have to be"));

    let deep = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));

    assert!(at(&deep, Format::Json).contains("too many values are inside of each other"));

    for (text, format) in [("{ \"a\": 1 }", Format::Json), ("a = 1\n", Format::Toml)] {
        let found = add_item(text, format, &key("a"), &value(json!({ "int": 1 })), &fill);

        assert_eq!(found, Err(SharedError::NoList("a".to_owned())));
    }
}

#[test]
fn a_checksum_is_for_what_a_file_says_and_not_for_its_looks() {
    let of = |text: &str| entry(text, Format::Json, &key("a"), "s").unwrap().unwrap();

    // A program that reads and writes the file does not keep zeros.

    assert_eq!(of(r#"{"a":1.50}"#), of(r#"{"a":1.5}"#));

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
fn a_section_can_begin_a_file_with_a_mark_of_its_encoding() {
    let with = format!("\u{feff}{}Mine.\n", put_section("", "keela", "One.").unwrap());

    assert_eq!(section(&with, "keela").unwrap(), Some("One.\n"));
    assert_eq!(remove_section(&with, "keela").unwrap(), "\u{feff}Mine.\n");
}

#[test]
fn a_section_has_marks_and_everything_around_it_stays() {
    for text in ["", "# Mine\n", "# Mine\n\n", "# Mine\r\n\r\nText.\r\n"] {
        let with = put_section(text, "keela", "One.\n\nTwo.").unwrap();

        assert!(with.starts_with(text), "{with}");
        assert_eq!(section(&with, "keela").unwrap().unwrap().replace('\r', ""), "One.\n\nTwo.\n");
        assert_eq!(section(&with, "other").unwrap(), None);

        let found = section(&with, "keela").unwrap().unwrap();

        assert_eq!(print_section(found, "s"), print_section("One.\n\nTwo.", "s"));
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
        "é", "0", "\u{a0}", "'", "\n\n", "\t",
    ];

    let files = JSON.iter().map(|text| (Format::Json, *text));
    let files: Vec<_> = files.chain(TOML.iter().map(|text| (Format::Toml, *text))).collect();
    let at = key("mcp.files");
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
        let is_item = next(2) == 0;

        let found = if is_item {
            add_item(&text, format, &at, &server(), &fill)
        } else {
            put_entry(&text, format, &at, &server(), &fill)
        };

        let Ok(Edited { text: with, made }) = found else { continue };

        taken += 1;

        // What was there before would be gone, too.
        if !matches!(entry(&text, format, &at, "s"), Ok(None)) {
            continue;
        }

        let without = if is_item {
            remove_item(&with, format, &at, 0).unwrap()
        } else {
            remove_entry(&with, format, &at).unwrap()
        };

        let without = tidy(without, format, &made);

        // The search also breaks lines in strange places, and there only the blanks can differ.

        assert!(is_alike(&text, &without, format), "{text}\n{with}\n{without}");
    }

    assert!(taken > 1_000, "{taken}");
}

#[test]
fn yaml_gets_lines_that_every_version_of_it_reads_alike() {
    let all = value(json!({ "map": [
        ["on", { "text": "off" }],
        ["n1", { "decimal": "1.50" }],
        ["empty", { "map": [] }],
        ["list", { "list": [
            { "map": [["a", { "text": "x: y # z" }], ["b", { "list": [{ "int": 1 }] }]] },
            { "list": [{ "bool": true }, { "list": [] }] }
        ] }],
        ["long", { "text": "one\n\u{85}\u{2028}\u{1f600}" }]
    ] }));

    let found = put_entry("a: 1\n", Format::Yaml, &key("k"), &all, &fill).unwrap();

    let wanted = r#"a: 1
k:
  "on": "off"
  n1: 1.50
  empty: {}
  list:
    - a: "x: y # z"
      b:
        - 1
    - - true
      - []
  long: "one\n\u0085\u2028\u{1f600}"
"#;

    assert_eq!(found.text, wanted.replace("\\u{1f600}", "\u{1f600}"));
}

#[test]
fn a_change_in_yaml_keeps_the_comment_beside_a_name() {
    let number = value(json!({ "int": 1 }));
    let small = value(json!({ "map": [["x", { "int": 1 }]] }));

    for (text, at, value, wanted) in [
        ("k: 2 # D.\nb: 3\n", "k", &number, "k: 1  # D.\nb: 3\n"),
        ("k:  # D.\n  # E.\n  y: 2 # F.\nb: 3\n", "k", &number, "k: 1  # D.\nb: 3\n"),
        ("k: 2 # D.\nb: 3\n", "k", &small, "k:  # D.\n  x: 1\nb: 3\n"),
        ("k: |\n  a\n\nb: 3\n", "k", &number, "k: 1\n\nb: 3\n"),
        ("k: [1,\n  2] # D.\n", "k", &small, "k:  # D.\n  x: 1\n"),
        ("a: { k: 2, b: 3 }\n", "a.k", &small, "a: { k: {x: 1}, b: 3 }\n"),
        ("k:\r\nb: 3\r\n", "k", &small, "k:\r\n  x: 1\r\nb: 3\r\n"),
        ("k:\nb: 3\n", "k.y", &number, "k:\n  \"y\": 1\nb: 3\n"),
        ("{}\n", "k", &number, "k: 1\n"),
        ("{ a: 1 }\n", "k", &small, "{ a: 1, k: {x: 1} }\n"),
        ("a: {\n  # None.\n}\n", "a.k", &number, "a: {\n  # None.\n  k: 1\n}\n"),
    ] {
        let found = put_entry(text, Format::Yaml, &key(at), value, &fill).unwrap();

        assert_eq!(found.text, wanted, "{text}");
    }

    let bare = |text: &str| remove_empty(text, Format::Yaml, &key("k")).unwrap();

    assert_eq!(bare("k: {}\nb: 1\n").as_deref(), Some("b: 1\n"));
    assert_eq!(bare("k: {}\n# About b.\nb: 1\n").as_deref(), Some("# About b.\nb: 1\n"));
    assert_eq!(bare("k: {}\n  # Off for now.\nb: 1\n"), None);
    assert_eq!(bare("k: {} # Mine.\n"), None);
}

#[test]
fn yaml_that_could_mean_something_elsewhere_is_refused() {
    let at = |text: &str| {
        let number = value(json!({ "int": 1 }));

        put_entry(text, Format::Yaml, &key("k.x"), &number, &fill).unwrap_err().to_string()
    };

    for (text, place, what) in [
        ("a: &one 1\nb: *one\n", "line 1, column 4", "anchors, aliases, and tags"),
        ("a: !x 1\n", "line 1, column 4", "anchors, aliases, and tags"),
        ("a: 1\n---\nb: 1\n", "line 2, column 1", "several documents"),
        ("a: 1\na: 2\n", "line 2, column 1", "there twice"),
        ("a:\n\tb: 1\n", "line 2, column 2", "here is a tab"),
        ("a:\n  b: 1\n c: 1\n", "line 3, column 2", "further in"),
        ("a: b: c\n", "line 1, column 5", "without quotes"),
        ("a: \"x\" y\n", "line 1, column 8", "nothing can follow"),
        ("a: 'x\n", "line 1, column 4", "has no end"),
        ("a: [1 2, 3}\n", "line 1, column 11", "a comma or the end"),
        ("a: @x\n", "line 1, column 4", "a value has to be here"),
        ("k: 1\n", "`k` has a value", "where names have to be"),
        ("- a\n", "the file has a value", "where names have to be"),
    ] {
        let found = at(text);

        assert!(found.starts_with(place) && found.contains(what), "{text}: {found}");
    }

    let deep = format!("a: {}", "[".repeat(200));

    assert!(at(&deep).contains("too many values"));
}

#[test]
fn a_variable_comes_and_goes_alone() {
    let plain = value(json!({ "text": "12:ab-c" }));

    let put = |text: &str, value: &Value| {
        put_entry(text, Format::Env, &key("TOKEN"), value, &|_| "a \"b\" \\ #c".to_owned())
    };

    for text in [
        "",
        "A=1\n",
        "A=1",
        "# Mine.\nexport A='x\ny' # One.\r\n\r\n",
        "\u{feff}A=1\n # Nothing.\n",
    ] {
        let with = put(text, &plain).unwrap().text;

        assert_eq!(with.replace("\r\n", "\n").matches("TOKEN=12:ab-c").count(), 1, "{with}");
        assert_eq!(remove_entry(&with, Format::Env, &key("TOKEN")).unwrap(), text, "{with}");
    }

    let secret = value(json!({ "secret": [{ "secret": "X" }] }));

    let found = put("TOKEN = old # Mine.\nB=2\n", &secret).unwrap().text;

    assert_eq!(found, "TOKEN = \"a \\\"b\\\" \\\\ #c\" # Mine.\nB=2\n");

    let error = |text: &str, value: &Value| put(text, value).unwrap_err().to_string();

    for odd in ["a${B}", "a\nb"] {
        let found = error("", &value(json!({ "text": odd })));

        assert!(found.starts_with("the value of `TOKEN` has a line end or a `${`"), "{found}");
    }

    assert!(error("TOKEN=1\nTOKEN=2\n", &plain).starts_with("line 2, column 1: this name is"));
    assert!(error("", &value(json!({ "list": [] }))).starts_with("`TOKEN` is no name"));
}

const DIGEST: &str = "jobs.[id=digest].prompt";

/// Puts what a record of a list says.
fn say(text: &str, prompt: &str) -> Result<Edited, SharedError> {
    put_entry(text, Format::Json, &key(DIGEST), &value(json!({ "text": prompt })), &fill)
}

#[test]
fn a_record_is_found_by_its_id_and_changed_alone() {
    let mine = "{\n  \"jobs\": [\n    { \"id\": \"mine\", \"prompt\": \"Hello.\" } // Mine.\n  ],\n  \"at\": 1\n}\n";

    let added = say(mine, "Sum up.").unwrap();

    assert_eq!(
        added.text,
        "{\n  \"jobs\": [\n    { \"id\": \"mine\", \"prompt\": \"Hello.\" }, // Mine.\n    {\n      \
         \"id\": \"digest\",\n      \"prompt\": \"Sum up.\"\n    }\n  ],\n  \"at\": 1\n}\n"
    );

    assert_eq!(added.made, [key("jobs.[id=digest]")]);

    // The program writes what it knows about the record, too.
    let used = added.text.replace("\"digest\"", "\"digest\", \"runs\": 3");
    let changed = say(&used, "Sum it up.").unwrap();

    assert_eq!(changed.text, used.replace("Sum up.", "Sum it up."));
    assert_eq!(changed.made, Vec::<Vec<String>>::new());

    let without = remove_entry(&changed.text, Format::Json, &key(DIGEST)).unwrap();

    assert!(without.contains("\"runs\": 3") && !without.contains("Sum"), "{without}");

    assert_eq!(
        remove_empty(&without, Format::Json, &key("jobs.[id=digest]")).unwrap().as_deref(),
        Some(mine)
    );
}

#[test]
fn the_first_record_makes_its_list() {
    let first = say("", "Sum up.").unwrap();

    assert_eq!(
        first.text,
        "{\n  \"jobs\": [\n    {\n      \"id\": \"digest\",\n      \"prompt\": \"Sum up.\"\n    }\n  ]\n}\n"
    );

    assert_eq!(first.made, [key("jobs"), key("jobs.[id=digest]")]);

    // A map can have such a name, too.
    let map = "{ \"jobs\": { \"[id=digest]\": { \"prompt\": \"a\" } } }";

    assert_eq!(say(map, "b").unwrap().text, map.replace("\"a\"", "\"b\""));
}

#[test]
fn a_record_that_nobody_can_name_stays_as_it_is() {
    let twice = r#"{ "jobs": [{ "id": "digest" }, { "id": "digest" }] }"#;

    assert_eq!(say(twice, "a"), Err(SharedError::Twice("digest".to_owned())));

    for other in [r#"{ "jobs": "none" }"#, r#"{ "jobs": 1 }"#] {
        assert_eq!(say(other, "a"), Err(SharedError::NoList("jobs".to_owned())));
    }
}

#[test]
fn a_name_that_is_no_text_is_another_one() {
    let small = value(json!({ "int": 1 }));

    for name in ["123", "on"] {
        let mine = format!("{name}: 2\n");
        let found = put_entry(&mine, Format::Yaml, &key(name), &small, &fill).unwrap();

        assert_eq!(found.text, format!("{mine}\"{name}\": 1\n"));
        assert_eq!(remove_entry(&found.text, Format::Yaml, &key(name)).unwrap(), mine);
    }
}

#[test]
fn a_variable_that_programs_read_in_two_ways_is_refused() {
    let put = |text: &str, value: serde_json::Value| {
        put_entry(text, Format::Env, &key("PEOPLE"), &self::value(value), &fill)
    };

    let unfit = Err(SharedError::Unfit("PEOPLE".to_owned()));

    for value in ["a b\\", "${HOME}", "a\nb", "a\u{2028}b"] {
        assert_eq!(put("", json!({ "text": value })), unfit, "{value:?}");
    }

    for text in ["PEOPLE=1\n'PEOPLE'=*\n", "PEOPLE=1\nexport\tPEOPLE=*\n", "A=1\rPEOPLE=*\n"] {
        assert!(
            matches!(put(text, json!({ "text": "2" })), Err(SharedError::Broken { .. })),
            "{text:?}"
        );
    }
}

#[test]
fn what_stands_around_a_variable_stays() {
    let small = value(json!({ "text": "abc" }));

    for (text, with, without) in [
        ("  export A=1\nB=2\n", "  export A=abc\nB=2\n", "B=2\n"),
        ("A= # Mine.\n", "A=abc # Mine.\n", "# Mine.\n"),
        ("A=\r\nB=2\r\n", "A=abc\r\nB=2\r\n", "B=2\r\n"),
        ("A= \r\nB=2\r\n", "A= abc\r\nB=2\r\n", "B=2\r\n"),
        ("A=1 # Mine.", "A=abc # Mine.", "# Mine."),
        ("\u{feff}A='1'\r\nB=2\r\n", "\u{feff}A=abc\r\nB=2\r\n", "\u{feff}B=2\r\n"),
    ] {
        assert_eq!(put_entry(text, Format::Env, &key("A"), &small, &fill).unwrap().text, with);
        assert_eq!(remove_entry(text, Format::Env, &key("A")).unwrap(), without);
    }

    // With other letters, it is the same variable on Windows alone, and there it is not the one of Keela.
    let both = put_entry("a=1\n", Format::Env, &key("A"), &small, &fill).map(|found| found.text);

    if cfg!(windows) {
        assert!(both.unwrap_err().to_string().contains("Windows makes no difference"));
    } else {
        let both = both.unwrap();

        assert_eq!(both, "a=1\nA=abc\n");
        assert_eq!(remove_entry(&both, Format::Env, &key("A")).unwrap(), "a=1\n");
    }
}
