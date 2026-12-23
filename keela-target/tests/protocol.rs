//! The protocol as the handbook shows it, and what Keela refuses to take from a plugin.

use keela_target::{
    Answer, Answered, Asked, Description, Existing, Export, Output, Question, Scope, Target,
    samples, serve, verify, without_one,
};

use serde_json::{Value, from_str, from_value, json, to_value};

const PAGE: &str = include_str!("../../keela-handbook/plugins.md");

/// Every example of one kind on the page.
fn examples(kind: &str) -> Vec<&'static str> {
    let begin = format!("```json {kind}\n");

    PAGE.split(&begin).skip(1).map(|rest| rest.split_once("```").unwrap().0).collect()
}

fn description() -> Description {
    let answer: Answered = from_str(examples("answer")[0]).unwrap();

    match answer.answer {
        Answer::Description(description) => description,
        other => panic!("{other:?}"),
    }
}

/// The outputs on the page.
fn outputs() -> Value {
    from_str::<Value>(examples("answer")[1]).unwrap()["answer"]["write"].clone()
}

fn mistakes_in(outputs: &Value) -> Vec<String> {
    let outputs: Vec<Output> = from_value(outputs.clone()).unwrap();

    description().mistakes_in(Scope::Project, &outputs)
}

#[test]
fn the_examples_are_the_protocol() {
    let (questions, answers) = (examples("question"), examples("answer"));

    assert_eq!((questions.len(), answers.len()), (3, 5));

    for text in questions {
        let message: Asked = from_str(text).unwrap();

        assert_eq!(to_value(&message).unwrap(), from_str::<Value>(text).unwrap());

        if let Question::Write { blocks, .. } = message.ask {
            assert_eq!(verify(&blocks, &[description()]).mistakes, []);
        }
    }

    for text in answers {
        let message: Answered = from_str(text).unwrap();

        assert_eq!(to_value(&message).unwrap(), from_str::<Value>(text).unwrap());
    }

    assert_eq!(description().mistakes(), [""; 0]);
    assert_eq!(mistakes_in(&outputs()), [""; 0]);
}

#[test]
fn a_description_has_to_make_sense() {
    let whole = to_value(description()).unwrap();

    for (path, value) in [
        ("/name", json!("agent")),
        ("/name", json!("deny")),
        ("/name", json!("My-Agent")),
        ("/title", json!("")),
        ("/version", json!("1\n2")),
        ("/features/0/of", json!("robot")),
        ("/features/3/of", json!("agent.maybe")),
        ("/features/1/field", json!("instructions")),
        ("/features/1/field", json!("instrucshuns")),
        ("/features/1/field", json!("targets")),
        ("/features/3/of", json!("skill.deny")),
        ("/name", json!("instructions")),
        ("/title", json!("a\u{202e}b")),
        ("/reads/0/path", json!("../")),
        ("/options/0/of", json!("robot")),
        ("/options/0/name", json!("a b")),
        ("/options/0/note", json!("")),
        ("/options/0/takes", json!({ "choice": [] })),
        ("/places", json!([])),
        ("/places/0/path", json!("/etc/")),
        ("/places/0/path", json!("../")),
        ("/places/0/path", json!("/")),
        ("/places/0/path", json!("")),
    ] {
        let mut changed = whole.clone();

        *changed.pointer_mut(path).unwrap() = value.clone();

        let description: Description = from_value(changed).unwrap();

        assert_eq!(description.mistakes().len(), 1, "{path} {value}: {:?}", description.mistakes());
    }
}

#[test]
fn an_answer_stays_in_its_places_and_says_each_thing_once() {
    let file = |path: &str| json!({ "file": { "path": path, "text": "" } });

    let section = |path: &str, text: &str| json!({ "section": { "path": path, "text": text } });

    let item = |key: &[&str], value: Value| json!({ "item": { "path": ".paper/a", "format": "json", "key": key, "value": value } });

    let entry = |path: &str, format: &str, key: &[&str], value: Value| json!({ "entry": { "path": path, "format": format, "key": key, "value": value } });

    let on = || json!({ "bool": true });
    let deep = (0..60).fold(on(), |inner, _| json!({ "list": [inner] }));

    for (outputs, wanted) in [
        (
            json!([entry(".paper/a", "json", &["b"], json!({ "decimal": "007" }))]),
            "that no file has",
        ),
        (
            json!([entry(".paper/a", "json", &["b"], json!({ "decimal": "1." }))]),
            "that no file has",
        ),
        (json!([file(".bashrc")]), "is in no place"),
        (json!([file(".paper/../a")]), "is in no place"),
        (json!([file(".paper/")]), "is in no place"),
        (json!([file(".paperback")]), "is in no place"),
        (json!([file(".paper/a"), file(".paper/A")]), "cannot both be there"),
        (json!([file(".paper/a"), file(".paper/a/b")]), "cannot both be there"),
        (json!([file(".paper/a"), file(".paper/a")]), "more than once"),
        (json!([file(".paper/a"), entry(".paper/a", "json", &["b"], on())]), "in two ways"),
        (json!([file(".paper/a.md"), section(".paper/a.md", "b")]), "in two ways"),
        (json!([section(".paper/a.md", "b"), section(".paper/a.md", "c")]), "more than once"),
        (json!([section(".paper/a.json", "b")]), "is no Markdown"),
        (json!([section(".paper/a.md", "<!-- keela end -->")]), "a mark of Keela"),
        (json!([item(&["b"], on()), item(&["b"], on())]), "more than once"),
        (json!([item(&["b"], on()), entry(".paper/a", "json", &["b"], on())]), "more than once"),
        (
            json!([entry(".paper/a", "json", &["b"], on()), item(&["b", "c"], on())]),
            "more than once",
        ),
        (json!([file(".paper/SETTIN~1.JSO")]), "is in no place"),
        (json!([entry(".paper/a", "json", &[], on())]), "a key that cannot be used"),
        (json!([entry(".paper/a", "json", &["b", ""], on())]), "a key that cannot be used"),
        (json!([entry(".paper/a", "json", &["b\u{1}c"], on())]), "a key that cannot be used"),
        (json!([entry(".paper/a", "json", &["b"], json!({ "usd": "1" }))]), "that no file has"),
        (
            json!([entry(".paper/a", "json", &["b"], json!({ "decimal": "1e9" }))]),
            "that no file has",
        ),
        (json!([entry(".paper/a", "json", &["b"], deep)]), "that no file has"),
        (
            json!([entry(
                ".paper/a",
                "json",
                &["b"],
                json!({ "map": [["c", on()], ["c", on()]] })
            )]),
            "that no file has",
        ),
        (
            json!([entry(".paper/a", "json", &["b"], json!({ "secret": [{ "secret": "a b" }] }))]),
            "that no file has",
        ),
        (
            json!([
                entry(".paper/a", "json", &["b"], on()),
                entry(".paper/a", "toml", &["c"], on()),
            ]),
            "in two ways",
        ),
        (
            json!([
                entry(".paper/a", "json", &["b"], on()),
                entry(".paper/a", "json", &["b"], on()),
            ]),
            "more than once",
        ),
        (
            json!([
                entry(".paper/a", "json", &["b", "c", "d"], on()),
                entry(".paper/a", "json", &["b-c"], on()),
                entry(".paper/a", "json", &["b"], on()),
            ]),
            "more than once",
        ),
    ] {
        let mistakes = mistakes_in(&outputs);

        assert!(
            mistakes.first().is_some_and(|first| first.contains(wanted)),
            "{outputs}: {mistakes:?}"
        );
    }

    let sound = json!([
        entry(".paper/a", "json", &["b", "c"], on()),
        entry(".paper/a", "json", &["b", "cd"], on()),
        entry(".paper/a", "json", &["B"], on()),
        entry(".paper/a", "json", &["n"], json!({ "decimal": "-0.50" })),
        item(&["list"], on()),
        item(&["list"], json!({ "bool": false })),
        file(".paper/deep/b.md"),
        section(".paper/shared.md", "Be kind."),
    ]);

    assert_eq!(mistakes_in(&sound), [""; 0]);
}

#[test]
fn what_is_new_is_refused_and_not_ignored() {
    for output in [
        json!({ "file": { "path": ".paper/a", "text": "", "owner": "root" } }),
        json!({ "command": { "run": ["rm"] } }),
    ] {
        assert!(from_value::<Output>(output).is_err());
    }
}

/// Damaged answers come from broken plugins, and none may end Keela.
#[test]
fn no_damaged_answer_ends_the_program() {
    let text = outputs().to_string();

    let mut count = 0;

    for index in 0..text.len() {
        for with in ["", "\"", "[", "{", "/", "0", "\\u0001"] {
            let changed = format!("{}{with}{}", &text[..index], &text[index + 1..]);

            if let Ok(outputs) = from_str::<Vec<Output>>(&changed) {
                description().mistakes_in(Scope::Home, &outputs);
                count += 1;
            }
        }
    }

    assert!(count > 100, "only {count} were still readable");
}

#[test]
fn a_sample_uses_everything_without_a_mistake() {
    let desk = include_str!("targets/desk.json");
    let phone = include_str!("targets/phone.json");

    for target in [desk, phone] {
        let target: Description = from_str(target).unwrap();
        let [nothing, whole] = samples(&target);

        assert_eq!(nothing, []);
        assert_eq!(verify(&whole, std::slice::from_ref(&target)).mistakes, []);

        let text = serde_json::to_string(&whole).unwrap();

        for name in target.features.iter().map(|feature| &feature.field) {
            let is_shown = text.contains(&format!("\"name\":\"{name}\""));

            assert!(is_shown, "{name}");
        }
    }
}

struct Nothing;

impl Target for Nothing {
    fn describe(&self) -> Description {
        description()
    }

    fn export(&self, _: Scope, _: &[Existing]) -> Result<Export, String> {
        Err("there is no paper".to_owned())
    }

    fn write(&self, _: Scope, _: &[keela_target::Block]) -> Result<Vec<Output>, String> {
        Ok(Vec::new())
    }
}

#[test]
fn the_side_of_a_plugin_answers_everything_with_one_line() {
    let ask = |question: &str| {
        let mut answer = Vec::new();

        serve(&Nothing, question.as_bytes(), &mut answer).unwrap();

        let answer = String::from_utf8(answer).unwrap();

        assert_eq!(answer.matches('\n').count(), 1);
        from_str::<Value>(&answer).unwrap()["answer"].clone()
    };

    let questions = examples("question");

    assert_eq!(ask(questions[0])["description"]["name"], "paper");
    assert_eq!(ask(questions[1]), json!({ "write": [] }));
    assert_eq!(ask(questions[2]), json!({ "failed": "there is no paper" }));
    assert_eq!(ask(r#"{"protocol":2,"new":1}"#), json!({ "speaks": [1] }));

    for question in ["", "[]", r#"{"protocol":1}"#, r#"{"protocol":1,"ask":"dance"}"#] {
        assert!(ask(question)["failed"].is_string());
    }
}

#[test]
fn no_part_of_a_message_can_be_overlooked() {
    let answer = from_str::<Value>(examples("answer")[0]).unwrap();

    for path in [
        "",
        "/answer/description",
        "/answer/description/features/0",
        "/answer/description/options/0",
    ] {
        let mut changed = answer.clone();

        changed.pointer_mut(path).unwrap()["warning"] = json!("x");

        assert!(from_value::<Answered>(changed).is_err(), "{path}");
    }
}

#[test]
fn an_export_is_checked_like_a_setup() {
    let agent = |fields: Value| json!({ "kind": "agent", "name": "a", "fields": fields });

    let field = |name: &str, value: Value| json!({ "name": name, "value": value });
    let text = || json!({ "text": "b" });

    for (blocks, left) in [
        (json!([{ "kind": "robot", "name": "a", "fields": [] }]), json!([])),
        (
            json!([{ "kind": "agent", "name": "../../a", "fields": [field("instructions", text())] }]),
            json!([]),
        ),
        (json!([agent(json!([field("instrucshuns", text())]))]), json!([])),
        (
            json!([agent(json!([field("instructions", text()), field("instructions", text())]))]),
            json!([]),
        ),
        (json!([agent(json!([field("instructions", json!({ "decimal": "1e9" }))]))]), json!([])),
        (json!([]), json!([{ "what": "a\u{1b}", "why": "b" }])),
    ] {
        let export: Export = from_value(json!({ "blocks": blocks, "left": left })).unwrap();

        assert_ne!(description().mistakes_in_export(&export), [""; 0], "{blocks} {left}");
    }
}

/// A plugin can answer with very many entries, and checking them has no limit in time.
#[test]
fn many_entries_are_checked_quickly() {
    let entries = (0..100_000).map(|index| {
        json!({ "entry": {
            "path": ".paper/a", "format": "json", "key": [format!("k{index}")], "value": { "bool": true }
        } })
    });

    let begin = std::time::Instant::now();

    assert_eq!(mistakes_in(&entries.collect()), [""; 0]);
    assert!(begin.elapsed() < std::time::Duration::from_secs(20), "{:?}", begin.elapsed());
}

#[test]
fn each_thing_is_left_out_once() {
    let target = description();
    let [_, whole] = samples(&target);
    let without: Vec<_> = without_one(&target).collect();

    // `mcp.run` stays, because no server is without it.

    assert_eq!(without.len(), target.features.len() + target.options.len() - 1);
    assert!(without.iter().all(|(_, blocks)| *blocks != whole));
}
