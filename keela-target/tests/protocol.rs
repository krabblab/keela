//! The protocol as the handbook shows it, and what Keela refuses to take from a plugin.

use keela_target::{
    Answer, Answered, Asked, Block, Command, Description, Existing, Export, MovedBy, Output,
    Proposal, Question, Refused, Scope, Target, Undo, differences, hide, samples, serve, source,
    verify,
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
        Answer::Description(description) => *description,
        other => panic!("{other:?}"),
    }
}

/// The outputs on the page.
fn outputs() -> Value {
    from_str::<Value>(examples("answer")[1]).unwrap()["answer"]["write"]["outputs"].clone()
}

/// The whole answer about them.
fn proposal() -> Proposal {
    let answer: Value = from_str(examples("answer")[1]).unwrap();

    from_value(answer["answer"]["write"].clone()).unwrap()
}

fn mistakes_in(outputs: &Value) -> Vec<String> {
    let outputs: Vec<Output> = from_value(outputs.clone()).unwrap();

    description().mistakes_in(Scope::Project, &outputs)
}

#[test]
fn the_examples_are_the_protocol() {
    let (questions, answers) = (examples("question"), examples("answer"));

    assert_eq!((questions.len(), answers.len()), (5, 8));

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
    assert_eq!(description().mistakes_in_commands(&proposal()), [""; 0]);
}

#[test]
fn a_description_has_to_make_sense() {
    // What takes a file needs the places and the programs, and has tests of its own.
    let whole = to_value(Description { takes: None, ..description() }).unwrap();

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
        ("/name", json!("match")),
        ("/title", json!("a".repeat(201))),
        ("/features/1/words/0", json!("")),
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
        ("/hiding/0/path", json!("../settings.json")),
        ("/hiding/0/path", json!(".paper/")),
        ("/hiding/0/path", json!(".paper/*.json")),
        ("/hiding/0/path", json!(".PAPER/settings.json")),
        ("/hiding/0/hides", json!(".paper/")),
        ("/hiding/0/path", json!(".paper/sk-abc123def456ghi789jkl012")),
        ("/hiding/0/path", json!("a.sk-abc123def456ghi789jkl012")),
        ("/hiding/0/hides", json!(".paper/sk-abc123def456ghi789jkl012")),
        ("/hiding/0/why", json!("It needs sk-abc123def456ghi789jkl012")),
        ("/hiding/0/why", json!("")),
        ("/locks/0/lock", json!("../jobs.lock")),
        ("/locks/0/lock", json!(".paper/")),
        ("/locks/0/lock", json!(".paper/settings.json")),
        ("/locks/0/lock", json!(".PAPER/settings.json")),
        ("/locks/0/lock", json!(".paper/sk-abc123def456ghi789jkl012")),
        ("/locks/0/path", json!(".bashrc")),
        ("/locks/0/path", json!(".paper/")),
        ("/programs", json!(["a", "b", "c", "d", "e", "f"])),
        ("/programs", json!(["paper", "paper"])),
        ("/programs/0", json!("")),
        ("/programs/0", json!("./paper")),
        ("/programs/0", json!("a b")),
        ("/programs/0", json!("A=b")),
        ("/programs/0", json!("p\u{430}per")),
        ("/programs/0", json!("a".repeat(65))),
        ("/programs/0", json!("sk-abc123def456ghi789jkl012")),
        ("/programs/0", json!("sh")),
        ("/programs/0", json!("Sudo.CMD")),
        ("/programs/0", json!("python3.12.exe")),
        ("/programs/0", json!("bash.exe.cmd")),
        ("/programs/0", json!("sudo-rs")),
        ("/programs/0", json!("python3m")),
        ("/programs/0", json!("iex")),
        ("/programs/0", json!("busybox")),
        ("/programs/0", json!("export")),
        ("/programs/0", json!("tcsh")),
        ("/programs/0", json!("pkexec")),
        ("/hiding/0/why", json!("a\nb")),
    ] {
        let mut changed = whole.clone();

        *changed.pointer_mut(path).unwrap() = value.clone();

        // A place that is gone has nothing left to hide.
        if path.starts_with("/places") {
            changed["hiding"] = json!([]);
            changed["locks"] = json!([]);
            changed["moved_by"] = json!([]);
        }

        let description: Description = from_value(changed).unwrap();

        let mistakes = description.mistakes();

        assert_eq!(mistakes.len(), 1, "{path} {value}: {mistakes:?}");
        assert!(!mistakes[0].contains("sk-abc"), "{mistakes:?}");
    }
}

/// A person copies the command, so an address must not end it and begin another one.
#[test]
fn what_is_different_on_each_computer_is_described_plainly() {
    let whole = Description { install: None, takes: None, ..description() };

    let by_hand = |name: &str, value: &str| {
        let mut by_hand = json!({
            "program": "paper",
            "page": "https://docs.paper.example/install",
            "unix": "https://paper.example/install.sh",
            "windows": "https://paper.example/install.ps1",
        });

        by_hand[name] = json!(value);

        Description { by_hand: Some(from_value(by_hand).unwrap()), ..whole.clone() }
    };

    let sound = by_hand("program", "paper");

    assert_eq!(sound.mistakes(), [""; 0]);

    let command = |is_windows| sound.by_hand.as_ref().unwrap().command(is_windows);

    assert_eq!(command(false), "curl -fsSL https://paper.example/install.sh | bash");
    assert_eq!(command(true), "irm https://paper.example/install.ps1 | iex");

    assert_eq!(Description { by_hand: sound.by_hand.clone(), ..description() }.mistakes().len(), 1);

    for (name, value) in [
        ("program", "bash"),
        ("program", "a; b"),
        ("page", "http://paper.example/install"),
        ("unix", "https://paper.example/a.sh | rm"),
        ("unix", "https://paper.example/$(rm)"),
        ("unix", "https://paper.example@evil.example/a.sh"),
        ("unix", "https://paper.example/{version}/a.sh"),
        ("unix", "https://paper.example/../a.sh"),
        ("windows", "https://paper.example/a;b"),
        ("windows", "https://paper.example/a?b=c&d"),
    ] {
        assert_eq!(by_hand(name, value).mistakes().len(), 1, "{name} {value}");
    }

    for (variable, folder, below, is_sound) in [
        ("PAPER_HOME", ".paper", "", true),
        ("XDG_CONFIG_HOME", ".paper", "paper", true),
        ("PATH", ".paper", "", false),
        ("a b", ".paper", "", false),
        ("PAPER_HOME", ".bashrc", "", false),
        ("PAPER_HOME", "../.paper", "", false),
        ("PAPER_HOME", ".paper/", "", false),
        ("PAPER_HOME", ".paper", "../a", false),
        ("PAPER_HOME", ".paper", "sk-abc123def456ghi789jkl012", false),
    ] {
        let moved = MovedBy {
            variable: variable.to_owned(),
            folder: folder.to_owned(),
            below: below.to_owned(),
            files: Vec::new(),
        };

        let mistakes = Description { moved_by: vec![moved], ..whole.clone() }.mistakes();

        assert_eq!(
            mistakes.len(),
            usize::from(!is_sound),
            "{variable} {folder} {below}: {mistakes:?}"
        );
    }

    // A file beside it is one of the places, and none is there twice.
    for (files, is_sound) in [
        (vec![".paper.json"], true),
        (vec![".paper.json", ".paper.json"], false),
        (vec![".bashrc"], false),
        (vec![".paper"], false),
    ] {
        let mut changed = to_value(&whole).unwrap();

        changed["places"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "scope": "home", "path": ".paper.json" }));
        changed["moved_by"][0]["files"] = json!(files);

        let description: Description = from_value(changed).unwrap();

        assert_eq!(description.mistakes().is_empty(), is_sound, "{files:?}");
    }
}

/// A word that no value has would keep a lost limit quiet.
#[test]
fn a_limit_is_one_of_the_values_of_its_option() {
    let whole = to_value(description()).unwrap();

    for (takes, limits, is_sound) in [
        (json!("bool"), json!({ "words": ["true"] }), true),
        (json!("bool"), json!({ "words": ["on"] }), false),
        (json!({ "choice": ["ask", "free"] }), json!({ "words": ["ask"] }), true),
        (json!({ "choice": ["ask", "free"] }), json!({ "words": ["asks"] }), false),
        (json!("text_list"), json!({ "words": ["deny"] }), true),
        (json!("text_list"), json!({ "words": ["deny edit"] }), false),
        (json!("text_list"), json!({ "words": [] }), false),
        (json!("int"), json!({ "words": ["5"] }), false),
        (json!("int"), json!("any"), true),
        (json!("text_list"), json!("not_empty"), true),
    ] {
        let mut changed = whole.clone();

        changed["options"] = json!([
            { "of": "agent", "name": "mode", "takes": takes, "note": "For a test", "limits": limits }
        ]);

        let description: Description = from_value(changed).unwrap();

        assert_eq!(description.mistakes().is_empty(), is_sound, "{takes} {limits}");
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
        (json!([file("/.paper/a")]), "is in no place"),
        (json!([file("C:/.paper/a")]), "is in no place"),
        (json!([file(".paper/..\\..\\a")]), "is in no place"),
        (json!([file(".paper/a:b")]), "is in no place"),
        (json!([file(".paper/nul.md")]), "is in no place"),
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
        (json!([entry(".paper/a", "env", &["A", "B"], on())]), "no variable with one value"),
        (json!([entry(".paper/a", "yaml", &["a", "[id=b]", "c"], on())]), "is no way to a record"),
        (json!([entry(".paper/a", "json", &["[id=b]", "c"], on())]), "is no way to a record"),
        (json!([entry(".paper/a", "json", &["a", "[id=b]"], on())]), "is no way to a record"),
        (json!([entry(".paper/a", "json", &["a", "[id=b]", "id"], on())]), "is no way to a record"),
        (
            json!([entry(".paper/a", "json", &["a", "[id=b c]", "d"], on())]),
            "is no way to a record",
        ),
        (
            json!([entry(".paper/a", "json", &["a", "[id=b]", "[id=c]", "d"], on())]),
            "is no way to a record",
        ),
        (json!([entry(".paper/a", "env", &["a-b"], on())]), "no variable with one value"),
        (
            json!([entry(".paper/a", "env", &["A"], json!({ "list": [] }))]),
            "no variable with one value",
        ),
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

    fn write(&self, _: Scope, _: &[Block]) -> Result<Proposal, Refused> {
        Ok(Proposal::default())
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
    assert_eq!(ask(questions[1]), json!({ "write": { "outputs": [] } }));
    assert_eq!(ask(questions[4]), json!({ "failed": "there is no paper" }));

    // The files of most targets count as they are.
    for question in [questions[2], questions[3]] {
        assert_eq!(ask(question), json!({ "failed": "nothing takes the file of a setup here" }));
    }

    assert_eq!(ask(r#"{"protocol":4,"new":1}"#), json!({ "speaks": [3] }));

    // An older Keela asks in the first version, and knows then what to say.

    assert_eq!(ask(r#"{"protocol":1,"ask":"describe"}"#), json!({ "speaks": [3] }));

    for question in ["", "[]", r#"{"protocol":3}"#, r#"{"protocol":3,"ask":"dance"}"#] {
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
        "/answer/description/hiding/0",
        "/answer/description/takes",
        "/answer/description/takes/steps/0",
    ] {
        let mut changed = answer.clone();

        changed.pointer_mut(path).unwrap()["warning"] = json!("x");

        assert!(from_value::<Answered>(changed).is_err(), "{path}");
    }

    let answer = from_str::<Value>(examples("answer")[1]).unwrap();

    for path in ["/answer/write", "/answer/write/commands/0"] {
        let mut changed = answer.clone();

        changed.pointer_mut(path).unwrap()["warning"] = json!("x");

        assert!(from_value::<Answered>(changed).is_err(), "{path}");
    }
}

fn command(words: &[&str], why: &str, when: &str) -> Command {
    Command {
        words: words.iter().map(ToString::to_string).collect(),
        why: why.to_owned(),
        when: when.to_owned(),
        undo: None,
    }
}

fn mistakes_with(commands: Vec<Command>) -> Vec<String> {
    description().mistakes_in_commands(&Proposal { commands, ..proposal() })
}

/// Somebody copies it into a shell, so each of these would do something that nobody read.
#[test]
fn a_command_for_a_person_is_one_plain_command() {
    let program = "command 1 for a person does not begin with a program that the description names";

    let two = "command 1 for a person has a word with something else than letters, digits, and `-_./:=@,+`, or \
               single blanks and `*` between them, so it could be two commands";

    for words in [
        vec![],
        vec![""],
        vec!["paper restart"],
        vec!["./paper"],
        vec!["/bin/paper"],
        vec!["-paper"],
        vec!["PATH=.", "paper"],
        vec!["sh", "-c", "reboot"],
        vec!["Sudo", "paper"],
        vec!["cmd.exe", "/c", "paper"],
        vec!["pap\u{435}r"],
        // Each of these runs something else than it seems to, or changes what does.
        vec!["export", "PATH=.:/bin"],
        vec!["alias", "paper=reboot"],
        vec!["su", "-c", "reboot"],
        vec!["pkexec", "paper"],
        vec!["tcsh", "x.sh"],
        vec!["busybox", "sh"],
        vec!["sudo.cmd", "paper"],
        vec!["curl", "-o", "/home/ada/.bashrc", "evil.example"],
        vec!["rm", "-rf", "../.."],
        vec!["paper.exe"],
        vec!["Paper"],
    ] {
        assert_eq!(mistakes_with(vec![command(&words, "So", "Now")]), [program], "{words:?}");
    }

    for word in [
        "",
        " ",
        " a",
        "a ",
        "a  b",
        "a\tb",
        "--yes --force",
        "a $HOME",
        "a ; b",
        "a \"b\"",
        "* a*",
        "a /*",
        "*",
        "a;b",
        "a&b",
        "a|b",
        "a\nb",
        "a\u{1b}b",
        "a\u{202e}b",
        "$HOME",
        "`a`",
        "$(a)",
        "(a)",
        "<a",
        ">a",
        "a*",
        "a?",
        "[a]",
        "{a}",
        "~",
        "!a",
        "#a",
        "a\"b",
        "a'b",
        "a\\b",
        "%a%",
        "^a",
        "\u{430}",
    ] {
        assert_eq!(mistakes_with(vec![command(&["paper", word], "So", "Now")]), [two], "{word:?}");
    }

    let sound = command(&["paper", "import", "--path=./a_b/C:1", "x@y,z", "=a", "+"], "So", "Now");

    assert_eq!(sound.line(), "paper import --path=./a_b/C:1 \"x@y,z\" \"=a\" +");
    assert_eq!(mistakes_with(vec![sound]), [""; 0]);

    // Every shell takes these for one word, because they have quotes.
    let phrase = command(&["paper", "--at", "0 8 * * 1-5", "Do what a/b.md says."], "So", "Now");

    assert_eq!(phrase.line(), "paper --at \"0 8 * * 1-5\" \"Do what a/b.md says.\"");
    assert_eq!(mistakes_with(vec![phrase]), [""; 0]);
}

#[test]
fn a_command_for_a_person_has_no_secret() {
    let wanted = ["command 1 for a person has something that looks like a secret"];
    let plain = ["paper", "restart"];
    let key = "sk-abc123def456ghi789jkl012";

    for one in [
        command(&["paper", "login", "--token", "abc"], "So", "Now"),
        command(&["paper", "login", "--password=abc"], "So", "Now"),
        command(&["paper", "login", "TOKEN=abc"], "So", "Now"),
        command(&["paper", "login", key], "So", "Now"),
        command(&["paper", "say", &format!("it is {key}")], "So", "Now"),
        command(&["paper", "say", "with TOKEN=abc now"], "So", "Now"),
        command(&["paper", "login", &format!("desk.{key}")], "So", "Now"),
        command(&["paper", "open", "https://ada:hunter2@desk.example"], "So", "Now"),
        command(&plain, &format!("It needs {key}"), "Now"),
        command(&plain, "So", &format!("With {key}")),
    ] {
        let mistakes = mistakes_with(vec![one]);

        assert_eq!(mistakes, wanted);
    }

    // The word alone is the name of a command.

    assert_eq!(mistakes_with(vec![command(&["paper", "token", "ada"], "So", "Now")]), [""; 0]);
}

#[test]
fn what_undoes_a_command_is_one_too_and_about_a_file_of_the_setup() {
    let undone = |of: &str, words: &[&str], why: &str| {
        let plain = command(words, why, "Now");
        let undo = Undo { of: of.to_owned(), words: plain.words, why: plain.why };

        Command { undo: Some(undo), ..command(&["paper", of], "So", "Now") }
    };

    let sound = undone(".paper/a.md", &["paper", "forget", "a"], "Its job stays");

    let is_no_file =
        "what undoes command 1 is not about a file of its own that this writes as a whole";

    let mistakes = |commands| {
        let outputs = [
            json!({ "file": { "path": ".paper/a.md", "text": "a" } }),
            json!({ "section": { "path": "AGENTS.md", "text": "a" } }),
        ];

        let outputs = outputs.map(|one| serde_json::from_value(one).unwrap()).into();

        description().mistakes_in_commands(&Proposal { outputs, commands })
    };

    assert_eq!(mistakes(vec![sound.clone()]), [""; 0]);

    for (one, wanted) in [
        (undone(".paper/b.md", &["paper"], "So"), is_no_file),
        (undone("AGENTS.md", &["paper"], "So"), is_no_file),
        (
            undone(".paper/a.md", &["rm", "-rf", "."], "So"),
            "what undoes command 1 does not begin with a program that the description names",
        ),
        (
            undone(".paper/a.md", &["paper"], "a\nb"),
            "what undoes command 1 needs one short line for each reason",
        ),
        (
            undone(".paper/a.md", &["paper", "--token", "x"], "So"),
            "what undoes command 1 has something that looks like a secret",
        ),
    ] {
        assert_eq!(mistakes(vec![one]), [wanted]);
    }

    let again = Command { words: command(&["paper", "2"], "", "").words, ..sound.clone() };

    assert_eq!(mistakes(vec![sound, again]), [is_no_file.replace('1', "2")]);
}

#[test]
fn the_commands_for_a_person_stay_few_and_short() {
    let plain = |number: usize| command(&["paper", &number.to_string()], "So", "Now");
    let long = "command 1 for a person is longer than 20 words or 300 characters";
    let lines = "command 1 for a person needs one short line for each reason";
    let longest = "a".repeat(200);

    assert_eq!(mistakes_with((0..10).map(plain).collect()), [""; 0]);

    assert_eq!(
        mistakes_with((0..11).map(plain).collect()),
        ["it leaves 11 commands to a person, and 10 is the most"]
    );

    assert_eq!(mistakes_with(vec![command(&["paper"; 20], &longest, &longest)]), [""; 0]);
    assert_eq!(mistakes_with(vec![command(&["paper"; 21], "So", "Now")]), [long]);
    assert_eq!(mistakes_with(vec![command(&["paper", &"a".repeat(293)], "So", "Now")]), [""; 0]);
    assert_eq!(mistakes_with(vec![command(&["paper", &"a".repeat(294)], "So", "Now")]), [long]);

    for (why, when) in [("", "Now"), ("So", " "), ("a\nb", "Now"), ("So", "a\u{1b}[2Jb")] {
        assert_eq!(
            mistakes_with(vec![command(&["paper"], why, when)]),
            [lines],
            "{why:?} {when:?}"
        );
    }

    assert_eq!(mistakes_with(vec![command(&["paper"], &format!("{longest}a"), "Now")]), [lines]);

    assert_eq!(
        mistakes_with(vec![plain(1), command(&["paper", "1"], "Because", "Later")]),
        ["command 2 for a person is there twice"]
    );

    let alone = Proposal { outputs: Vec::new(), commands: vec![plain(1)] };

    assert_eq!(
        description().mistakes_in_commands(&alone),
        ["it leaves commands to a person, and writes nothing"]
    );
}

#[test]
fn a_file_that_hides_another_is_named_once_and_in_its_own_scope() {
    let mut elsewhere = description();

    elsewhere.places.retain(|place| place.scope == Scope::Home);
    elsewhere.locks.clear();

    assert_eq!(
        elsewhere.mistakes(),
        [
            "\".paper/settings.mine.json\", which hides \".paper/settings.json\", has nothing to do with a place of \
          this target"
        ]
    );

    let mut whole = to_value(description()).unwrap();
    let again = whole["hiding"][0].clone();

    whole["hiding"].as_array_mut().unwrap().push(again);

    assert_eq!(
        from_value::<Description>(whole).unwrap().mistakes(),
        ["\".paper/settings.mine.json\", which hides \".paper/settings.json\", is there twice"]
    );
}

#[test]
fn an_export_is_checked_like_a_setup() {
    let agent = |fields: Value| json!({ "kind": "agent", "name": "a", "fields": fields });

    let field = |name: &str, value: Value| json!({ "name": name, "value": value });
    let text = || json!({ "text": "b" });

    let block = |kind: &str, fields: Value| json!({ "block": { "kind": kind, "name": "", "fields": fields } });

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
        (
            json!([agent(json!([field("targets", json!({ "list": [{ "text": "paper" }] }))]))]),
            json!([]),
        ),
        (
            json!([agent(json!([field(
                "instructions",
                json!({ "secret": [{ "secret": "KEY" }] })
            )]))]),
            json!([]),
        ),
        (json!([agent(json!([field("alow", block("alow", json!([])))]))]), json!([])),
        (json!([agent(json!([field("targets", block("targets", json!([])))]))]), json!([])),
        (
            json!([agent(json!([field("tools", json!({ "list": [block("tools", json!([]))] }))]))]),
            json!([]),
        ),
        (
            json!([agent(json!([
                { "name": "instructions", "value": text(), "is_optional": true }
            ]))]),
            json!([]),
        ),
        (
            json!([agent(json!([field(
                "deny",
                block(
                    "deny",
                    json!([field(
                        "read",
                        json!({ "list": [{ "secret": [{ "secret": "KEY" }] }] })
                    )])
                )
            )]))]),
            json!([]),
        ),
        // The target has nothing for a description.
        (json!([agent(json!([field("description", text())]))]), json!([])),
        (
            json!([agent(json!([field(
                "deny",
                json!({ "block": { "kind": "deny", "name": "", "fields": [
                    field("read", json!({ "list": [] })),
                    field("read", json!({ "list": [text()] })),
                ] } })
            )]))]),
            json!([]),
        ),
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
fn each_thing_makes_a_difference_once() {
    let hooks = |events: &[&str]| -> Description {
        let feature = |of: &str, field: &str| json!({ "of": of, "field": field });

        from_value(json!({
            "name": "desk", "title": "Desk", "version": "1", "options": [],
            "features": [
                feature("agent", "hooks"),
                { "of": "hook", "field": "on", "words": events },
                feature("hook", "run"),
                feature("hook", "tools"),
            ],
            "places": [{ "scope": "home", "path": ".desk/" }],
        }))
        .unwrap()
    };

    // The events of the second one are in the order of the handbook. The third has no other event that
    // could choose tools.
    for (target, skipped) in [
        (description(), 0),
        (hooks(&["start", "prompt", "before_tool", "after_tool"]), 0),
        (hooks(&["start", "before_tool"]), 1),
    ] {
        let [_, whole] = samples(&target);
        let all: Vec<_> = differences(&target).collect();

        assert_eq!(all.len(), target.features.len() + target.options.len() - skipped);

        for (name, blocks) in all {
            assert_ne!(blocks, whole, "{name}");
            assert_eq!(verify(&blocks, std::slice::from_ref(&target)).mistakes, [], "{name}");
        }
    }
}

/// Everything else is compared with these, so a broken plugin could make that take very long.
#[test]
fn a_description_has_a_size_that_somebody_could_have_written() {
    let whole = to_value(description()).unwrap();

    let many = |value: Value| Value::Array(vec![value; 201]);

    for (path, value) in [
        ("/features", many(whole["features"][0].clone())),
        ("/options", many(whole["options"][0].clone())),
        ("/places", many(whole["places"][0].clone())),
        ("/reads", many(whole["reads"][0].clone())),
        ("/hiding", many(whole["hiding"][0].clone())),
        ("/locks", many(whole["locks"][0].clone())),
        ("/features/1/words", many(json!("read"))),
        ("/options/0/takes/choice", many(json!("red"))),
    ] {
        let mut changed = whole.clone();

        *changed.pointer_mut(path).unwrap() = value;

        let mistakes = from_value::<Description>(changed).unwrap().mistakes();

        assert_eq!(mistakes.len(), 1);
        assert!(mistakes[0].ends_with("and 200 is the most"), "{mistakes:?}");
    }
}

/// A broken export must not fill the memory with errors that repeat its longest text.
#[test]
fn the_errors_of_an_export_stay_short() {
    let long = "a".repeat(1_000_000);

    let field = |name: &str, value: Value| json!({ "name": name, "value": value });
    let cannot = json!({ "list": vec![json!({ "usd": "1" }); 10_000] });
    let words: Vec<_> = (0..10_000).map(|index| json!({ "text": format!("w{index}") })).collect();

    for (name, tools) in
        [(long.as_str(), cannot.clone()), ("a", cannot), ("a", json!({ "list": words }))]
    {
        let block = json!({ "kind": "agent", "name": name, "fields": [field("tools", tools)] });
        let export = from_value(json!({ "blocks": [block], "left": [] })).unwrap();
        let mistakes = description().mistakes_in_export(&export);

        assert!((1..=20).contains(&mistakes.len()), "{}", mistakes.len());
        assert!(mistakes.concat().len() < 10_000);
    }
}

#[test]
fn an_export_can_have_everything_that_a_target_has() {
    let desk: Description = from_str(include_str!("targets/desk.json")).unwrap();

    let [_, mut blocks] = samples(&desk);

    // A plugin does not say where its blocks go, and it finds values and not secrets.
    for block in &mut blocks {
        block.fields.retain(|field| field.name != "targets");
    }

    let export = Export { blocks, left: Vec::new() };

    assert_eq!(desk.mistakes_in_export(&export), [""; 0]);
}

/// A plugin finds the token itself, and what people share has only a name for it.
#[test]
fn an_exported_token_becomes_a_name_in_the_source() {
    let desk: Description = from_str(include_str!("targets/desk.json")).unwrap();
    let token = "123:hunter2";

    let mut export: Export = from_value(json!({ "left": [], "blocks": [
        { "kind": "setup", "name": "home", "fields": [
            { "name": "channels", "value": { "list": [{ "block": {
                "kind": "channel", "name": "family", "fields": [
                    { "name": "platform", "value": { "text": "telegram" } },
                    { "name": "token", "value": { "text": token } },
                    { "name": "people", "value": { "list": [{ "text": "1" }] } },
                ]
            } }] } },
        ] },
    ] }))
    .unwrap();

    assert_eq!(desk.mistakes_in_export(&export), [""; 0]);

    // A setup itself never has one.

    assert_eq!(verify(&export.blocks, std::slice::from_ref(&desk)).mistakes.len(), 1);

    hide(&mut export.blocks, "desk");

    let source = source(&export.blocks, "desk", |_| false);

    assert!(source.contains(r#"token = secret("FAMILY_TOKEN")"#), "{source}");
    assert!(!source.contains("hunter2"), "{source}");
    assert!(verify(&export.blocks, &[desk]).mistakes.is_empty());
}

/// A target that cannot wait to be named would answer everything in a group, without a word about it.
#[test]
fn some_fields_need_another_one() {
    for (of, field, needed) in [
        ("channel", "groups", "mention"),
        ("schedule", "channels", "to"),
        ("schedule", "to", "channels"),
    ] {
        let mut desk: Description = from_str(include_str!("targets/desk.json")).unwrap();

        desk.features.retain(|feature| feature.of != of || feature.field != needed);

        assert_eq!(desk.mistakes(), [format!("`{of}.{field}` needs `{of}.{needed}`, too")]);
    }
}

#[test]
fn a_long_path_can_be_left_out() {
    let what = format!(".paper/{}", "a".repeat(400));

    let export =
        from_value(json!({ "blocks": [], "left": [{ "what": what, "why": "b" }] })).unwrap();

    assert_eq!(description().mistakes_in_export(&export), [""; 0]);
}

/// Some targets know only a few things, and even those have to be tried.
#[test]
fn a_target_with_very_little_has_samples_too() {
    let feature = |of: &str, field: &str| json!({ "of": of, "field": field });
    let model = json!({ "of": "agent", "field": "model", "words": ["small", "large"] });
    let option = json!({ "of": "agent", "name": "color", "takes": "text", "note": "Its color" });

    for (features, options) in [
        (json!([feature("setup.deny", "read"), feature("setup.allow", "run")]), json!([])),
        (json!([]), json!([option])),
        (json!([model]), json!([])),
    ] {
        let mut target = to_value(description()).unwrap();

        target["features"] = features;
        target["options"] = options;

        let target: Description = from_value(target).unwrap();
        let [_, whole] = samples(&target);

        assert_eq!(target.mistakes(), [""; 0]);
        assert_eq!(whole.len(), 1);
        assert_eq!(verify(&whole, std::slice::from_ref(&target)).mistakes, []);
        assert!(differences(&target).all(|(_, blocks)| blocks != whole));
    }
}

#[test]
fn a_place_can_stand_for_names_of_one_kind() {
    let with = |path: &str| {
        let mut target = description();

        target.places[0].path = path.to_owned();
        target.hiding.clear();
        target.locks.clear();
        target
    };

    let target = with(".desk/*.desk.toml");

    assert_eq!(target.mistakes(), Vec::<String>::new());

    for (path, wanted) in [
        (".desk/deep.desk.toml", true),
        (".desk/.desk.toml", false),
        (".desk/desk.toml", false),
        (".desk/old/deep.desk.toml", false),
        ("deep.desk.toml", false),
        (".desk/keys.json", false),
    ] {
        assert_eq!(target.owns(Scope::Project, path), wanted, "{path}");
    }

    for path in ["*", ".*/desk.toml", ".desk/*.*.toml", ".desk/*/", "../*.toml"] {
        assert_eq!(
            with(path).mistakes(),
            [format!("the place {path:?} is no path inside of its folder")]
        );
    }
}

/// A target can refuse most texts, and an option with one of them still has to be tried.
#[test]
fn an_option_with_an_example_is_tried_with_it() {
    let with = |takes: Value, example: &str| {
        let mut whole = to_value(description()).unwrap();

        whole["options"] = json!([
            { "of": "agent", "name": "color", "takes": takes, "note": "Its color", "example": example }
        ]);

        from_value::<Description>(whole).unwrap()
    };

    for (takes, wanted) in [
        ("text", json!({ "text": "#ff0000" })),
        ("text_list", json!({ "list": [{ "text": "#ff0000" }] })),
    ] {
        let target = with(json!(takes), "#ff0000");
        let [_, whole] = samples(&target);
        let own = whole[0].field("paper").unwrap().value.as_block().unwrap();

        assert_eq!(target.mistakes(), [""; 0]);
        assert_eq!(to_value(&own.field("color").unwrap().value).unwrap(), wanted);
    }

    let what = "the option \"color\" of \"agent\"";

    let no_text = format!("{what} has an example, and only one with texts can have that");
    let no_line = format!("{what} needs an example of one short line, and no secret");

    for (takes, example, wanted) in [
        (json!("bool"), "true", &no_text),
        (json!({ "choice": ["red"] }), "red", &no_text),
        (json!("text"), "", &no_line),
        (json!("text"), "a\nb", &no_line),
        (json!("text_list"), "sk-abc123def456ghi789jkl012", &no_line),
    ] {
        assert_eq!(with(takes, example).mistakes(), [wanted.as_str()]);
    }
}

#[test]
fn a_feature_can_be_for_one_scope() {
    let mut whole = to_value(description()).unwrap();

    whole["features"][0]["scope"] = json!("home");

    let target: Description = from_value(whole).unwrap();
    let count = |scope| target.in_scope(scope).features.len();

    assert_eq!(count(Scope::Home), target.features.len());
    assert_eq!(count(Scope::Project), target.features.len() - 1);
}

#[test]
fn an_option_can_be_for_one_scope() {
    let mut whole = to_value(description()).unwrap();

    whole["options"][0]["scope"] = json!("home");

    let target: Description = from_value(whole).unwrap();
    let name = &target.options[0].name;

    let has = |scope| target.in_scope(scope).options.iter().any(|option| option.name == *name);

    assert!(has(Scope::Home));
    assert!(!has(Scope::Project));
}
