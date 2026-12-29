//! How a program takes the file of a setup, and what Keela refuses to run or to believe.

use keela_target::{Answer, Answered, Block, Description, Does, Ended, Ran, Took};
use serde_json::{Value, from_str, from_value, json, to_value};

const PAGE: &str = include_str!("../../keela-handbook/plugins.md");
const KEY: &str = "sk-abc123def456ghi789jkl012";

fn whole() -> Value {
    let example = PAGE.split("```json answer\n").nth(1).unwrap().split_once("```").unwrap().0;
    let answered: Answered = from_str(example).unwrap();

    match answered.answer {
        Answer::Description(description) => to_value(description).unwrap(),
        other => panic!("{other:?}"),
    }
}

/// What is wrong once something in `takes` is another one.
fn mistakes_with(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let mut changed = whole();

    change(&mut changed["takes"]);

    from_value::<Description>(changed).unwrap().mistakes()
}

#[test]
fn a_setup_can_name_the_folder_of_another_program() {
    let mut whole = whole();
    let wrong = "the folder of the program needs an option of a setup that takes a text, and one of its variables";

    whole["options"] =
        json!([{ "of": "setup", "name": "home", "takes": "text", "note": "Where it is" }]);

    whole["takes"]["folder"] = json!({ "option": "home", "variable": "PAPER_HOME" });

    let sound: Description = from_value(whole.clone()).unwrap();

    assert_eq!(sound.mistakes(), [""; 0]);

    for (what, other) in [("option", "house"), ("variable", "PAPER_HOUSE")] {
        let mut broken = whole.clone();

        broken["takes"]["folder"][what] = json!(other);

        assert_eq!(from_value::<Description>(broken).unwrap().mistakes(), [wrong], "{other}");
    }

    let setup = |name: &str, own: Value| -> Block {
        from_value(json!({ "kind": "setup", "name": name, "fields": [
            { "name": "paper", "value": { "block": { "kind": "paper", "name": "", "fields": own } } }
        ]}))
        .unwrap()
    };

    let at = |folder: &str| json!([{ "name": "home", "value": { "text": folder } }]);

    assert_eq!(sound.folder_in(&[setup("a", json!([]))]), Ok(None));

    let same = [setup("a", at("~/shop")), setup("b", json!([])), setup("c", at("~/shop"))];

    assert_eq!(sound.folder_in(&same), Ok(Some("~/shop".to_owned())));

    assert_eq!(
        sound.folder_in(&[setup("a", at("~/shop")), setup("b", at("~/home"))]).unwrap_err(),
        "this setup has more than one `home` for Paper. Write a file of its own for each"
    );
}

#[test]
fn only_plain_commands_that_somebody_saw_can_run() {
    assert_eq!(mistakes_with(|_| ()), [""; 0]);

    let words = "needs `file` once to check or take it, `new` once to show or save something, and none of them elsewhere";
    let secret = "has something that looks like a secret";
    let plain = "has a word with something else than letters, digits, and `-_./:=@,+`";

    for (step, name, commands, why) in [
        (0, "look", json!([]), "needs 1 to 3 commands"),
        (0, "look", json!([["file"], ["file"], ["file"], ["file"]]), "needs 1 to 3 commands"),
        (0, "look", json!([["file"]]), words),
        (1, "check", json!([[{ "text": "check" }]]), words),
        (2, "show", json!([[{ "text": "show" }, "file"]]), words),
        (3, "save", json!([["new", "new"]]), words),
        (4, "take", json!([["file", "file"]]), words),
        (4, "take", json!([[{ "text": "a; rm" }, "file"]]), plain),
        (4, "take", json!([[{ "text": "a b" }, "file"]]), plain),
        (6, "restart", json!([[{ "text": KEY }]]), secret),
        (6, "restart", json!([[{ "text": "--token" }]]), secret),
        (
            6,
            "restart",
            json!([[]]),
            "has a command without a word, or with more than 20 words or 200 characters",
        ),
    ] {
        let wanted = format!("the step `{name}` {why}");

        assert_eq!(
            mistakes_with(|takes| takes["steps"][step]["commands"] = commands.clone()),
            [wanted],
            "{commands}"
        );
    }

    // The program can say itself where a copy goes.
    let save = mistakes_with(|takes| takes["steps"][3]["commands"] = json!([[{ "text": "copy" }]]));

    assert_eq!(save, [""; 0]);
}

#[test]
fn a_program_only_takes_a_file_of_its_target() {
    for file in [".bashrc", ".paper/", ".paper/*.json", "../settings.json"] {
        assert_eq!(
            mistakes_with(|takes| takes["file"] = json!(file)),
            ["the file that a program takes is no single file of its `places`"],
            "{file}"
        );
    }

    assert_eq!(
        mistakes_with(|takes| takes["program"] = json!("scissors")),
        [
            "the program that takes a file is none of its `programs`",
            "the program that it installs is another one than the one that takes its file"
        ]
    );
}

#[test]
fn no_step_is_missing_or_there_twice() {
    let without = |step: usize| {
        mistakes_with(|takes| {
            takes["steps"].as_array_mut().unwrap().remove(step);
        })
    };

    for (step, name) in [(0, "look"), (1, "check"), (2, "show"), (4, "take")] {
        assert_eq!(without(step), [format!("the step `{name}` is missing")]);
    }

    assert_eq!(without(3), ["the step `replace` needs the step `save`"]);
    assert_eq!(without(5), [""; 0]);
    assert_eq!(without(6), [""; 0]);

    assert_eq!(
        mistakes_with(|takes| takes["steps"][5]["does"] = json!("take")),
        ["the step `take` is there twice"]
    );
}

fn ran(does: Does, status: i32) -> Ran {
    let ended = Ended { status, output: String::new(), errors: String::new() };

    Ran { does, ended: vec![ended], file: None }
}

fn mistakes(does: Does, status: i32, took: &Value) -> Vec<String> {
    from_value::<Took>(took.clone()).unwrap().mistakes(&ran(does, status))
}

#[test]
fn a_step_that_failed_is_never_done() {
    let done = json!({ "done": { "at": null } });

    for (does, name) in [
        (Does::Check, "check"),
        (Does::Save, "save"),
        (Does::Take, "take"),
        (Does::Replace, "replace"),
        (Does::Restart, "restart"),
    ] {
        assert_eq!(mistakes(does, 0, &done), [""; 0]);

        assert_eq!(
            mistakes(does, 1, &done),
            [format!("it says that `{name}` is done, although a command failed")]
        );
    }

    let copy = json!({ "done": { "at": "/home/ada/copies/1" } });

    assert_eq!(mistakes(Does::Save, 0, &copy), [""; 0]);
    assert_eq!(mistakes(Does::Take, 0, &copy), ["its answer does not fit the step `take`"]);
    assert_eq!(mistakes(Does::Look, 0, &done), ["its answer does not fit the step `look`"]);
    assert_eq!(mistakes(Does::Show, 0, &done), ["its answer does not fit the step `show`"]);
}

#[test]
fn how_a_program_is_here_can_be_shown() {
    let stands = |field: &str, value: &str| {
        let mut stands = json!({
            "version": "1.2.0",
            "home": "/home/ada/.paper",
            "is_set_up": true,
            "is_running": false
        });

        stands[field] = json!(value);
        mistakes(Does::Look, 1, &json!({ "stands": stands }))
    };

    assert_eq!(stands("cannot", "it is too old"), [""; 0]);

    for (field, value) in [("version", ""), ("home", "a\u{202e}b"), ("cannot", "a\nb")] {
        assert_eq!(
            stands(field, value),
            ["the version, the home, and what it cannot do need one short line each"]
        );
    }

    assert_eq!(
        stands("cannot", KEY),
        ["how the program is here has something that looks like a secret"]
    );
}

#[test]
fn a_setting_has_one_name_that_can_be_shown() {
    let settings = |names: &[&str]| {
        let settings: Vec<_> =
            names.iter().map(|name| json!({ "name": name, "value": KEY })).collect();

        mistakes(Does::Show, 0, &json!({ "settings": settings }))
    };

    assert_eq!(settings(&["a.b", "a.c"]), [""; 0]);

    for names in [&["a", "a"][..], &[""], &["a\nb"], &[KEY]] {
        assert_eq!(
            settings(names),
            [
                "each setting needs a name of one short line, once, without something that looks like a secret"
            ]
        );
    }

    assert_eq!(settings(&vec!["a"; 10_001]), ["it has 10001 settings, and 10000 is the most"]);
}

/// Whoever installs a plugin reads these names, so each has to be one, and none may change what runs.
#[test]
fn a_variable_says_where_something_is_and_changes_nothing_else() {
    let wrong = "the variables that its program needs are at most 10 names in capital letters, each once, with at most 60 letters and without `KEELA_` before them";

    let many: Vec<_> = (0..11).map(|number| format!("HOME_{number}")).collect();

    for names in [
        json!(["paper_home"]),
        json!([KEY]),
        json!(["KEELA_CALLS"]),
        json!(["A=B"]),
        json!(["PAPER_HOME", "PAPER_HOME"]),
        json!(["X".repeat(61)]),
        json!(many),
    ] {
        assert_eq!(mistakes_with(|takes| takes["variables"] = names.clone()), [wrong], "{names}");
    }

    for name in ["LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "NODE_OPTIONS", "PATH", "BASH_ENV"] {
        let loading = format!(
            "its program cannot get the variable {name}, because that one can make a program run something else"
        );

        assert_eq!(
            mistakes_with(|takes| takes["variables"] = json!(["PAPER_HOME", name])),
            [loading]
        );
    }
}
