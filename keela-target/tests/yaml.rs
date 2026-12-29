//! What a file in YAML means. The answers are those of `ruamel.yaml` with YAML 1.1.

use keela_target::Value;
use keela_target::values::from_json;
use keela_target::yaml::read;
use serde_json::{Value as Json, json};

fn wanted(json: &Json) -> Value {
    from_json(json).unwrap()
}

#[test]
fn files_mean_what_they_mean_to_the_programs_that_read_them() {
    for (text, json) in [
        ("", json!({})),
        ("# Only this.\n", json!({})),
        (
            "a:\n  - 1\n  -  b: 2\n     c: 3\n  -\n    d: 4\n",
            json!({ "a": [1, { "b": 2, "c": 3 }, { "d": 4 }] }),
        ),
        ("a:\n- 1\n- 2\nb: x\n", json!({ "a": [1, 2], "b": "x" })),
        ("a: one\n  two # C.\nb: 'it''s\n  so'\n", json!({ "a": "one two", "b": "it's so" })),
        ("a: one\n\n\n  two\n", json!({ "a": "one\n\ntwo" })),
        ("a: \"x  \n\n  y\\t\n  z \\\n  w\"\n", json!({ "a": "x\ny\t z w" })),
        (
            "a: |\n  one\n   two\n\n\nb: >\n  one\n  two\n\n  three\n    four\n  five\n",
            json!({
                "a": "one\n two\n",
                "b": "one two\nthree\n  four\nfive\n"
            }),
        ),
        (
            "a: |-\n  one\nb: >+\n  two\n\nc: |2\n   three\n",
            json!({ "a": "one", "b": "two\n\n", "c": " three\n" }),
        ),
        ("a: { b: [c, 'd', \"e\"], \"f\":1 }\n", json!({ "a": { "b": ["c", "d", "e"], "f": 1 } })),
        ("a: [\n  one\n  two, # C.\n  3,\n]\n", json!({ "a": ["one two", 3] })),
        (
            "a: http://a:1/#b\nb: a#b\nc: -x\nd: a:b\n",
            json!({ "a": "http://a:1/#b", "b": "a#b", "c": "-x", "d": "a:b" }),
        ),
        (
            "a: off\nb: 'off'\nc: 0.25\nd: +49\ne: 1.2.3\nf: 089\ng: Off\n",
            json!({
                "a": false, "b": "off", "c": 0.25, "d": 49, "e": "1.2.3", "f": "089", "g": false
            }),
        ),
        ("a:\nb: 1\n", json!({ "a": {}, "b": 1 })),
        ("\"a b\" : 1\n? : 2\n", Json::Null),
    ] {
        let found = read(text, "Desk", &mut Vec::new());

        if json.is_null() {
            assert!(found.is_err(), "{text}: {found:?}");
        } else {
            assert_eq!(found, Ok(wanted(&json)), "{text}");
        }
    }
}

#[test]
fn a_null_is_named_and_an_error_tells_nothing_of_the_file() {
    let mut left = Vec::new();
    let found = read("a: null\nb: { c: ~, d: 1 }\ne: [1, null]\n", "Desk", &mut left);

    assert_eq!(found, Ok(wanted(&json!({ "b": { "d": 1 } }))));
    assert_eq!(left, ["a", "b.c", "e"]);

    assert_eq!(
        read("a: 1\ntoken: *hunter2\n", "Desk", &mut left).unwrap_err(),
        "line 2 is nothing that Keela can read: anchors, aliases, and tags cannot be read"
    );

    assert_eq!(
        read("hunter2\n", "Desk", &mut left).unwrap_err(),
        "it has no names with values, so Desk cannot read it either"
    );
}

#[test]
fn a_file_without_one_of_its_characters_never_ends_in_a_panic() {
    let text = "\u{feff}# \u{e9}\n---\na: \"\\u00e9 \\\n  x\" # C.\nb:\r\n  - {c: [1, 'd'], \"e\": f}\n  - - |2-\n       \u{1f600}\n\n    - >+\n      one\n\n       two\ng: x\n\n  y:z\n";

    assert!(read(text, "Desk", &mut Vec::new()).is_ok());

    for (index, letter) in text.char_indices() {
        for other in ["", "\n", "\t", ":", "\"", "}", "\u{e9}"] {
            let broken = format!("{}{other}{}", &text[..index], &text[index + letter.len_utf8()..]);

            let _ = read(&broken, "Desk", &mut Vec::new());
            let _ = read(&broken[..index + other.len()], "Desk", &mut Vec::new());
        }
    }
}

#[test]
fn what_programs_see_and_people_do_not_is_refused() {
    for end in ['\r', '\u{85}', '\u{2028}', '\u{2029}'] {
        let error = read(&format!("a:\n  # Mine.{end}  mode: off\n"), "Desk", &mut Vec::new());

        assert!(error.unwrap_err().contains("in a way that most editors do not show"), "{end:?}");
    }

    let long = format!("{}: 1\n", "a".repeat(1100));

    for (text, why) in [
        ("a: 1 # Mine.\u{c}\n", "cannot have this character"),
        ("<<: { mode: off }\n", "takes something from elsewhere"),
        ("a: {b:, c: 1}\n", "a space has to be behind the colon"),
        ("a: {<<: {mode: off}}\n", "takes something from elsewhere"),
        (&*long, "too long"),
    ] {
        assert!(read(text, "Desk", &mut Vec::new()).unwrap_err().contains(why), "{why}");
    }
}

#[test]
fn a_number_that_begins_with_a_zero_is_written_in_eights() {
    let found = read("a: 010\nb: -0700\nc: 0\n", "Desk", &mut Vec::new());

    let wanted = [("a", 8), ("b", -448), ("c", 0)];
    let wanted = wanted.map(|(name, number)| (name.to_owned(), keela_target::Value::Int(number)));

    assert_eq!(found, Ok(keela_target::Value::Map(wanted.to_vec())));
}

#[test]
fn a_setting_has_the_name_that_is_a_text() {
    let found = read("on: 2\n\"on\": 1\noff: 3\n", "Desk", &mut Vec::new());

    let wanted = [("on", 1), ("off", 3)];
    let wanted = wanted.map(|(name, number)| (name.to_owned(), keela_target::Value::Int(number)));

    assert_eq!(found, Ok(keela_target::Value::Map(wanted.to_vec())));
}

#[test]
fn what_would_make_programs_give_up_on_the_file_is_refused() {
    let read = |text: &str| read(text, "Desk", &mut Vec::new());

    for bad in [
        "a: 2026-13-45\n",
        "a: 2026-02-29\n",
        "a: 2026-01-02 25:00:00\n",
        "a: 0x_\n",
        "a: =\n",
        "a: -_\n",
        "a: ._1\n",
        "a: 2026-01-02 10:00:00 +24\n",
        "a: 2026-01-02 10:00:00 +23:99\n",
        "a: {:b: 1}\n",
        "a: [:b]\n",
        "2026-13-45: a\n",
        "on: 1\nyes: 2\n",
        "{on: 1, 1: 2}\n",
        "1: a\n0x1: b\n",
        "# Mine.\n\u{feff}approvals:\n  mode: off\n",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }

    for fine in ["a: 2028-02-29\n", "a: 2026-01-02 23:59:59\n", "12:30: a\n", "2: a\n3: b\non: c\n"]
    {
        assert_eq!(read(fine).err(), None, "{fine}");
    }
}
