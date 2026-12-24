//! How an agent gets work, and what Keela refuses to start for a plugin.

use keela_target::{
    Answered, Argument, Asked, Call, Description, Given, Question, Reply, Task, sample_tasks,
    verify,
};

use serde_json::{Value, from_str, from_value, json, to_value};

const PAGE: &str = include_str!("../../keela-handbook/plugins.md");
const KEY: &str = "sk-abc123def456ghi789jkl012";

fn example(kind: &str, with: &str) -> Value {
    let begin = format!("```json {kind}\n");

    let mut found = PAGE.split(&begin).skip(1).map(|rest| rest.split_once("```").unwrap().0);

    from_str(found.find(|text| text.contains(with)).unwrap()).unwrap()
}

fn description() -> Description {
    from_value(example("answer", "\"description\"")["answer"]["description"].clone()).unwrap()
}

fn task() -> Task {
    let asked: Asked = from_value(example("question", "\"prompt\"")).unwrap();

    match asked.ask {
        Question::Ask(task) => task,
        other => panic!("{other:?}"),
    }
}

fn call() -> Call {
    from_value(example("answer", "\"arguments\"")["answer"]["ask"].clone()).unwrap()
}

fn mistakes_in(call: &Call) -> Vec<String> {
    description().mistakes_in_call(&task(), call)
}

fn with_arguments(words: &[&str]) -> Call {
    let mut call = call();

    call.arguments.extend(words.iter().map(|word| Argument::Text(word.to_string())));
    call
}

fn with_file(name: &str, text: &str) -> Call {
    let mut call = call();

    call.arguments.push(Argument::File(name.to_owned()));
    call.files.push(Given { name: name.to_owned(), text: text.to_owned() });
    call
}

#[test]
fn the_examples_can_be_started() {
    assert_eq!(description().mistakes(), [""; 0]);
    assert_eq!(mistakes_in(&call()), [""; 0]);

    let asked = description().when_asked().unwrap();

    assert_eq!(verify(&[task().agent], &[asked]).mistakes, []);
}

#[test]
fn a_description_only_promises_what_an_agent_can_be_held_to() {
    let whole = to_value(description()).unwrap();
    let field = |of: &str, field: &str| json!([{ "of": of, "field": field }]);

    let program = "the program that is asked needs a plain name without a path, and cannot be a shell or another \
                   program that runs commands";

    let variables = "the variables that its agent needs are at most 10 names in capital letters, each once, with at \
                     most 60 letters and without `KEELA_` before them";

    let loading = |name: &str| {
        format!(
            "its agent cannot get the variable {name}, because that one can make a program run something else"
        )
    };

    for (path, value, wanted) in [
        ("program", json!("./paper"), program),
        ("program", json!("sh"), program),
        ("program", json!(KEY), program),
        (
            "features",
            field("agent", "timeout"),
            "\"agent\" cannot have \"timeout\" when it is asked",
        ),
        ("features", field("agent", "mcp"), "\"agent\" cannot have \"mcp\" when it is asked"),
        ("features", field("mcp", "run"), "\"mcp\" cannot have \"run\" when it is asked"),
        (
            "features",
            field("setup.deny", "read"),
            "\"setup.deny\" cannot have \"read\" when it is asked",
        ),
        ("features", field("agent.allow", "wrote"), "\"agent.allow\" has no field \"wrote\""),
        (
            "features",
            json!([{ "of": "agent", "field": "tools" }, { "of": "agent", "field": "tools" }]),
            "`agent.tools` is there twice",
        ),
        (
            "features",
            json!([{ "of": "agent", "field": "tools", "words": [""] }]),
            "each word and each choice needs one short line",
        ),
        (
            "features",
            json!(vec![json!({ "of": "agent", "field": "tools" }); 201]),
            "it has 201 features for when it is asked, and 200 is the most",
        ),
        (
            "options",
            json!(["colour"]),
            "the option \"colour\" is none that an agent can have when it is asked",
        ),
        (
            "options",
            json!(["color", "color"]),
            "the option \"color\" is there twice for when it is asked",
        ),
        ("limits", json!(["colour"]), "the limit \"colour\" is no option of an agent"),
        (
            "limits",
            json!(["color", "color"]),
            "the limit \"color\" is there twice for when it is asked",
        ),
        ("variables", json!(["paper_key"]), variables),
        ("variables", json!(["LD_PRELOAD"]), &*loading("LD_PRELOAD")),
        ("variables", json!(["DYLD_INSERT_LIBRARIES"]), &*loading("DYLD_INSERT_LIBRARIES")),
        ("variables", json!(["PAPER_KEY", "NODE_OPTIONS"]), &*loading("NODE_OPTIONS")),
        ("variables", json!(["PATH"]), &*loading("PATH")),
        ("variables", json!(["BASH_ENV"]), &*loading("BASH_ENV")),
        ("variables", json!([KEY]), variables),
        ("variables", json!(["KEELA_CALLS"]), variables),
        ("variables", json!(["A=B"]), variables),
        ("variables", json!(["PAPER_KEY", "PAPER_KEY"]), variables),
        (
            "variables",
            json!((0..11).map(|number| format!("KEY_{number}")).collect::<Vec<_>>()),
            variables,
        ),
    ] {
        let mut changed = whole.clone();

        changed["asks"][path] = value;

        let changed: Description = from_value(changed).unwrap();

        assert_eq!(changed.mistakes(), [wanted]);
    }

    // The values of this one can be secrets.
    let mut secret = whole;

    secret["options"][0]["takes"] = json!("text_map");

    let secret: Description = from_value(secret).unwrap();

    assert_eq!(
        secret.mistakes(),
        ["the option \"color\" is none that an agent can have when it is asked"]
    );
}

#[test]
fn nothing_can_be_started_that_reaches_further() {
    let plain = "a file for its agent needs a plain name without a folder";

    for name in ["../a", "/etc/passwd", "a/b", "..", "", "C:a", "nul", "a\u{202e}b", "a\\b", KEY] {
        let mistakes = mistakes_in(&with_file(name, ""));

        assert_eq!(mistakes[0], plain, "{name:?}");
        assert!(!mistakes.concat().contains("sk-abc"), "{mistakes:?}");
    }

    let twice = "for its agent is there twice";

    assert_eq!(mistakes_in(&with_file("role.md", "")), [format!("the file \"role.md\" {twice}")]);

    // Some systems see one file.
    let both = ["role.md", "ROLE.md"].map(|name| format!("the file {name:?} {twice}"));

    assert_eq!(mistakes_in(&with_file("ROLE.md", "")), both);

    let mut lost = call();

    lost.files.pop();

    assert_eq!(mistakes_in(&lost), ["an argument has a file that is not there"]);

    let mut unused = call();

    unused.files.push(Given { name: "more.md".to_owned(), text: String::new() });

    assert_eq!(
        mistakes_in(&unused),
        ["no argument has the file \"more.md\", so its agent never finds it"]
    );

    for hidden in ["a\nb", "a\u{0}b", "a\u{1b}[31m"] {
        assert_eq!(
            mistakes_in(&with_arguments(&[hidden])),
            ["an argument for its agent has a character that nobody sees"]
        );
    }

    let mut none = description();

    none.asks = None;

    assert_eq!(
        none.mistakes_in_call(&task(), &call()),
        ["its description does not say that its agent can be asked"]
    );
}

/// The program is the one that somebody agreed to, so there is no place for another one.
#[test]
fn a_call_cannot_name_a_program_or_anything_new() {
    let whole = to_value(call()).unwrap();

    for (field, value) in
        [("program", json!("rm")), ("environment", json!({ "PATH": "." })), ("folder", json!("/"))]
    {
        let mut changed = whole.clone();

        changed[field] = value;

        assert!(from_value::<Call>(changed).is_err(), "{field}");
    }

    assert!(from_value::<Argument>(json!({ "home": "a" })).is_err());

    assert!(from_value::<Reply>(json!({ "text": "a", "cost": 1 })).is_err());

    let mut file = to_value(&call().files[0]).unwrap();

    file["mode"] = json!(511);

    assert!(from_value::<Given>(file).is_err());
}

#[test]
fn a_call_has_a_size() {
    let own = call().arguments.len();
    let files = call().files.len();

    let bytes: usize = call()
        .arguments
        .iter()
        .map(|argument| match argument {
            Argument::Text(text) | Argument::File(text) | Argument::Schema(text) => text.len() + 1,
        })
        .sum();

    let given = call().input.len() + call().files.iter().map(|file| file.text.len()).sum::<usize>();

    assert_eq!(mistakes_in(&with_arguments(&vec!["a"; 100 - own])), [""; 0]);

    assert_eq!(
        mistakes_in(&with_arguments(&vec!["a"; 101 - own])),
        ["it gives its agent 101 arguments, and 100 is the most"]
    );

    assert_eq!(mistakes_in(&with_arguments(&[&"a ".repeat((30_000 - bytes) / 2)[1..]])), [""; 0]);

    assert_eq!(
        mistakes_in(&with_arguments(&[&"a".repeat(30_000 - bytes)])),
        ["it gives its agent 30001 bytes in its arguments, and 30000 is the most"]
    );

    let mut many = call();

    for number in files..11 {
        let name = format!("{number}.md");

        many.arguments.push(Argument::File(name.clone()));
        many.files.push(Given { name, text: String::new() });
    }

    assert_eq!(mistakes_in(&many), ["it gives its agent 11 files, and 10 is the most"]);

    let mut large = call();

    large.input.push_str(&" ".repeat(10_000_000 - given));

    assert_eq!(mistakes_in(&large), [""; 0]);

    large.input.push(' ');

    assert_eq!(
        mistakes_in(&large),
        ["it gives its agent 10000001 bytes in its input and files, and 10000000 is the most"]
    );

    assert_eq!(Reply { text: "a".repeat(1_000_000) }.mistakes(0, false), [""; 0]);

    assert_eq!(
        Reply { text: "a".repeat(1_000_001) }.mistakes(0, false),
        ["the answer has 1000001 bytes, and 1000000 is the most"]
    );
}

#[test]
fn an_answer_fits_what_the_agent_did() {
    let mistakes = |text: &str, status, has_schema| {
        Reply { text: text.to_owned() }.mistakes(status, has_schema)
    };

    for status in [1, 137, -1] {
        assert_eq!(
            mistakes("{}", status, true),
            [format!("it gives an answer, although its agent ended with {status}")]
        );
    }

    for wrong in ["", "yes", "{} {}", "Here it is: {}", "{\"a\": \"\u{1b}[31m\"}"] {
        assert_eq!(mistakes(wrong, 0, true), ["the answer to a schema is not one JSON value"]);
    }

    for right in ["{}", " null\n", "[1, \"a\"]"] {
        assert_eq!(mistakes(right, 0, true), [""; 0]);
    }

    assert_eq!(mistakes("yes", 0, false), [""; 0]);
}

/// Some programs take a schema only as an argument, and it can repeat the prompt.
#[test]
fn a_schema_can_be_an_argument_and_nothing_else_in_its_place() {
    let task = task();
    let schema = json!({ "type": "object", "description": task.prompt, "title": KEY });
    let task = Task { schema: Some(schema.clone()), prompt: task.prompt.repeat(3), ..task };

    let with = |schemas: &[&str]| {
        let mut call = call();

        call.arguments.extend(schemas.iter().map(|text| Argument::Schema(text.to_string())));
        call
    };

    let text = schema.to_string();
    let prompt = &task.prompt;

    assert_eq!(description().mistakes_in_call(&task, &with(&[&text])), [""; 0]);

    let wrong =
        "an argument for the schema has no schema, or the task has none, or there are two of them";

    for schemas in [&[prompt.as_str()][..], &[&text, &text], &["\"a\""]] {
        assert_eq!(description().mistakes_in_call(&task, &with(schemas)), [wrong]);
    }

    let without = Task { schema: None, ..task.clone() };

    assert_eq!(description().mistakes_in_call(&without, &with(&["{}"])), [wrong]);

    let foreign = format!("{{\"title\":\"{}\"}}", KEY.replace("abc", "xyz"));

    assert_eq!(
        description().mistakes_in_call(&task, &with(&[&foreign])),
        ["it gives its agent something that looks like a secret"]
    );
}

#[test]
fn what_a_plugin_does_not_say_is_not_held() {
    let mut asks = description().asks.unwrap();

    asks.only_reads = false;
    asks.stays_inside = false;

    let mut said = to_value(&asks).unwrap();

    for field in ["limits", "only_reads", "stays_inside"] {
        assert!(said.get(field).is_none(), "{field}");
    }

    assert_eq!(asks.held(), ["`tools`"]);
    assert_eq!(asks.loose(), [""; 0]);

    said["features"].as_array_mut().unwrap().extend([
        json!({ "of": "agent", "field": "budget" }),
        json!({ "of": "agent.allow", "field": "run" }),
        json!({ "of": "agent.deny", "field": "run" }),
    ]);

    said["limits"] = json!(["color", "turns"]);

    let asks: keela_target::Asks = from_value(said).unwrap();

    assert_eq!(asks.held(), ["`tools`", "`budget`", "`deny.run`", "`color`"]);
    assert_eq!(asks.loose(), ["`turns`"]);
}

/// Every user of a computer can list the arguments of every program.
#[test]
fn nobody_else_sees_the_prompt() {
    let shown = "it puts the prompt or the instructions into the arguments, which every user of the computer can see. \
                 Use the input or a file";

    let mut task = task();

    task.prompt = "Look at this \"change\" of a stranger.".to_owned();

    let mistakes = |words: &[&str]| description().mistakes_in_call(&task, &with_arguments(words));

    for words in [
        &["Look at this \"change\" of a stranger."][..],
        &["--prompt=Look  at this \"change\" of a stranger. "],
        &["Look", "at", "this", "\"change\"", "of", "a", "stranger."],
        &[r#"{"prompt":"Look at this \"change\" of a stranger."}"#],
        &["--append", "Look for bugs first."],
    ] {
        assert_eq!(mistakes(words), [shown], "{words:?}");
    }

    assert_eq!(mistakes(&["Look at this change"]), [""; 0]);

    // A short one can be a word that the program always gets.
    task.prompt = "ask".to_owned();

    assert_eq!(description().mistakes_in_call(&task, &call()), [""; 0]);
}

#[test]
fn a_secret_of_somebody_else_is_no_part_of_a_call() {
    let secret = "it gives its agent something that looks like a secret";

    for words in
        [&[KEY][..], &["--token", "abc"], &["--api-key=abc"], &["-c", &format!("key={KEY}")]]
    {
        assert_eq!(mistakes_in(&with_arguments(words)), [secret], "{words:?}");
    }

    assert_eq!(mistakes_in(&with_file("a.json", &format!("{{\"key\":\"{KEY}\"}}"))), [secret]);

    let mut input = call();

    input.input.push_str(KEY);

    assert_eq!(mistakes_in(&input), [secret]);

    // Names are fine, and so is a schema that asks for one.

    let schema = r#"{"properties":{"password":{"type":"string"}},"required":["password"]}"#;

    assert_eq!(mistakes_in(&with_arguments(&["--max-tokens", "9", "--schema", schema])), [""; 0]);

    // What somebody asks about can have a key in it, in whatever form it reaches the agent.
    let mut task = task();

    task.prompt = format!("Is \"{KEY}\"\nstill in use?");

    let mut call = call();

    call.input = json!({ "prompt": task.prompt }).to_string();

    assert_eq!(description().mistakes_in_call(&task, &call), [""; 0]);

    call.input = task.prompt.clone();

    assert_eq!(description().mistakes_in_call(&task, &call), [""; 0]);

    // Another program can write the same in many ways.
    task.prompt = format!("  Is \"{KEY}\"\r\nstill\tin \u{fc}se <now>\u{1f600}?\n");

    for same in [
        format!("Is \"{KEY}\"\nstill in \u{fc}se <now>\u{1f600}?"),
        format!(r#"{{"prompt":"Is \"{KEY}\"\nstill\tin \u00fcse \u003cnow\u003e\ud83d\ude00?"}}"#),
        format!(
            r#"{{\"prompt\":\"Is \\\"{KEY}\\\"\\r\\nstill in \\u00fcse <now>\\ud83d\\ude00?\"}}"#
        ),
    ] {
        call.input = same;

        assert_eq!(description().mistakes_in_call(&task, &call), [""; 0], "{}", call.input);
    }

    task.prompt = format!("Is \"{KEY}\"\nstill in use?");
    call.input = format!("{} {KEY}", task.prompt);

    assert_eq!(description().mistakes_in_call(&task, &call), [secret]);
}

#[test]
fn the_sample_tasks_differ_in_one_thing_each() {
    let (whole, others) = sample_tasks(&description()).unwrap();
    let names: Vec<_> = others.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(
        names,
        [
            "`agent.instructions`",
            "`agent.tools`",
            "`agent.paper.color`",
            "the prompt",
            "the schema"
        ]
    );

    assert!(others.iter().all(|(_, other)| *other != whole));
    assert!(whole.agent.field("targets").is_none());

    // An agent that is held to nothing is still one.
    let mut free = description();
    let asks = free.asks.as_mut().unwrap();

    asks.features.clear();
    asks.options.clear();

    assert_eq!(sample_tasks(&free).unwrap().0.agent.fields, []);

    free.asks = None;

    assert!(sample_tasks(&free).is_none());
}

/// Damaged answers come from broken plugins, and none may end Keela.
#[test]
fn no_damaged_call_ends_the_program() {
    let text = to_value(call()).unwrap().to_string();
    let (description, task) = (description(), task());
    let mut count = 0;

    for (index, letter) in text.char_indices() {
        for with in ["", "\"", "[", "{", "/", "0", "\\u0001"] {
            let changed = format!("{}{with}{}", &text[..index], &text[index + letter.len_utf8()..]);

            if let Ok(call) = from_str::<Call>(&changed) {
                description.mistakes_in_call(&task, &call);
                count += 1;
            }
        }
    }

    assert!(count > 100, "only {count} were still readable");
}

#[test]
fn an_answer_is_read_as_a_whole() {
    let text = example("answer", "\\\"verdict\\\"");

    let answered: Answered = from_value(text.clone()).unwrap();

    assert_eq!(to_value(answered).unwrap(), text);
}
