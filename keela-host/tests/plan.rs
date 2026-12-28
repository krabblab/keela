//! A plan says everything that will change, and touches nothing of somebody else.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use keela_host::{
    Action, Drift, Elsewhere, Exposure, Hidden, Left, Ownership, Plan, PlanRequest, Wanted, apply,
    plan,
};

use keela_target::{Ability, AbilityKind, Command, Hiding, Output, Scope};
use serde_json::{Value, json};

struct Folder(PathBuf, RefCell<Ownership>);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-plan-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("project")).unwrap();

        let ownership = Ownership::open_in(&folder.join("state"), &folder.join("project"));

        Self(folder, RefCell::new(ownership.unwrap()))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join("project").join(path);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join("project").join(path)).ok()
    }

    fn plan(&self, wanted: &[Wanted]) -> Plan {
        self.plan_of("/team.keela", wanted, None)
    }

    fn plan_of(&self, source: &str, wanted: &[Wanted], only: Option<&str>) -> Plan {
        self.plan_over(source, wanted, only, &[])
    }

    /// A plan that overwrites some parts, whatever somebody made of them.
    fn plan_over(
        &self,
        source: &str,
        wanted: &[Wanted],
        only: Option<&str>,
        names: &[&str],
    ) -> Plan {
        let root = self.0.join("project");
        let overwrite = names.iter().map(|name| (*name).to_owned()).collect();

        let request = PlanRequest {
            root: &root,
            is_home: false,
            source,
            section: "team",
            wanted,
            only,
            overwrite: &overwrite,
            is_unread: &|name| name == "LOCKED",
            is_end: wanted.is_empty(),
        };

        let value_of = |name: &str| match name {
            "MISSING" | "LOCKED" => None,
            "SHORT" => Some("e".to_owned()),
            name => Some(format!("value of {name}")),
        };

        plan(&request, &self.1.borrow(), value_of).unwrap()
    }

    fn apply(&self, plan: Plan) {
        assert_eq!(plan.conflicts, []);

        apply(&self.0.join("project"), &plan, &mut self.1.borrow_mut()).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wanted(outputs: Value) -> Wanted {
    let outputs: Vec<Output> = serde_json::from_value(outputs).unwrap();

    Wanted {
        target: "desk".to_owned(),
        outputs,
        abilities: Vec::new(),
        hiding: Vec::new(),
        locks: Vec::new(),
        commands: Vec::new(),
        secrets: BTreeSet::new(),
    }
}

fn file(text: &str) -> Value {
    json!({ "file": { "path": ".desk/a.md", "text": text } })
}

fn server(command: &str) -> Value {
    let value = json!({ "map": [
        ["command", { "text": command }],
        ["env", { "map": [["TOKEN", { "secret": [{ "secret": "TOKEN" }] }]] }]
    ] });

    json!({ "entry": {
        "path": ".desk/settings.json", "format": "json", "key": ["mcp", "files"], "value": value
    } })
}

fn hook(command: &str) -> Value {
    json!({ "item": {
        "path": ".desk/settings.json", "format": "json", "key": ["hooks", "stop"],
        "value": { "text": command }
    } })
}

fn section(text: &str) -> Value {
    json!({ "section": { "path": "DESK.md", "text": text } })
}

/// The action and the path of each change.
fn changes(plan: &Plan) -> Vec<(Action, &str)> {
    plan.changes.iter().map(|change| (change.action, change.part.path())).collect()
}

#[test]
fn a_setup_comes_changes_and_goes_without_a_trace() {
    use Action::{Add, Change, Remove};

    let folder = Folder::new("whole");
    let settings = "{\n  // Mine.\n  \"mcp\": { \"mine\": { \"command\": \"x\" } }\n}\n";

    folder.write(".desk/settings.json", settings);
    folder.write("DESK.md", "# Mine\n");

    let first = [wanted(json!([file("One."), server("files"), hook("a"), section("Be kind.")]))];
    let plan = folder.plan(&first);

    assert_eq!(
        changes(&plan),
        [
            (Add, ".desk/a.md"),
            (Add, ".desk/settings.json"),
            (Add, ".desk/settings.json"),
            (Add, "DESK.md"),
        ]
    );

    let entry = plan.changes.iter().find(|change| !change.secrets.is_empty()).unwrap();

    assert!(entry.secrets.contains("TOKEN"));
    assert_eq!(folder.read(".desk/a.md"), None, "a plan changes nothing");

    folder.apply(plan);

    assert!(folder.read(".desk/settings.json").unwrap().contains("value of TOKEN"));

    // The same again has nothing to do.
    let plan = folder.plan(&first);

    assert_eq!((changes(&plan).len(), plan.unchanged, plan.files.len()), (0, 4, 0));

    let second = [wanted(json!([file("Two."), server("other"), hook("b"), hook("c")]))];
    let plan = folder.plan(&second);

    assert_eq!(
        changes(&plan),
        [
            (Change, ".desk/a.md"),
            (Change, ".desk/settings.json"),
            (Add, ".desk/settings.json"),
            (Change, ".desk/settings.json"),
            (Remove, "DESK.md"),
        ]
    );

    folder.apply(plan);

    assert_eq!(folder.read("DESK.md").unwrap(), "# Mine\n");

    let plan = folder.plan(&[]);

    assert!(plan.changes.iter().all(|change| change.action == Remove));

    folder.apply(plan);

    assert_eq!(folder.read(".desk/settings.json").unwrap(), settings);
    assert_eq!(folder.read(".desk/a.md"), None);
    assert_eq!(folder.1.borrow().owned(), []);
}

/// An entry in a TOML file, as a table or as a line.
fn row(key: &[&str], is_table: bool) -> Value {
    let text = json!({ "text": "x" });
    let value = if is_table { json!({ "map": [["a", text]] }) } else { text };

    json!({ "entry": { "path": ".desk/a.toml", "format": "toml", "key": key, "value": value } })
}

#[test]
fn a_last_line_without_an_end_has_none_afterwards() {
    let (table, line) = (row(&["mcp", "files"], true), row(&["model"], false));

    let list = json!({ "item": {
        "path": ".desk/a.toml", "format": "toml", "key": ["hooks", "stop"],
        "value": { "map": [["run", { "text": "x" }]] }
    } });

    for toml in ["a = 1", "a = 1\r\nb = 2", "[t]\na = 1", "# Mine.", "a = 1\n\n[mcp]\nb = 1  "] {
        for markdown in ["# Mine", "# Mine\r\n\r\nText."] {
            let folder = Folder::new("unended");

            folder.write(".desk/a.toml", toml);
            folder.write("DESK.md", markdown);

            // Step by step, with two setups, and with the first part gone before the last.
            for (source, outputs) in [
                ("/one.keela", json!([table, line, section("One.")])),
                ("/two.keela", json!([list])),
                ("/one.keela", json!([line, section("Two.")])),
                ("/one.keela", json!([table])),
                ("/one.keela", json!([])),
                ("/two.keela", json!([])),
            ] {
                folder.apply(folder.plan_of(source, &[wanted(outputs)], None));
            }

            assert_eq!(folder.read(".desk/a.toml").as_deref(), Some(toml));

            assert_eq!(folder.read("DESK.md").as_deref(), Some(markdown));
            assert_eq!(folder.1.borrow().owned(), []);
        }
    }
}

#[test]
fn a_line_that_somebody_added_since_then_keeps_its_end() {
    let folder = Folder::new("ended");

    folder.write("DESK.md", "# Mine");
    folder.apply(folder.plan(&[wanted(json!([section("One.")]))]));

    let text = folder.read("DESK.md").unwrap();

    folder.write("DESK.md", &format!("{text}And more of mine.\n"));
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read("DESK.md").unwrap(), "# Mine\nAnd more of mine.\n");

    let setup = wanted(json!([row(&["mcp"], true)]));

    // A line that is as long as the old one is another one, also in its place.
    for lines in ["a = 1\nb = 2\n", "b = 2\n"] {
        folder.write(".desk/a.toml", "a = 1");
        folder.apply(folder.plan(std::slice::from_ref(&setup)));

        let text = folder.read(".desk/a.toml").unwrap();

        folder.write(".desk/a.toml", &text.replace("a = 1\n", lines));
        folder.apply(folder.plan(&[]));

        assert_eq!(folder.read(".desk/a.toml").unwrap(), lines);
    }

    // Without its marks, the section is gone already, and whoever did that chose the end.
    folder.write("DESK.md", "# Mine");
    folder.apply(folder.plan(&[wanted(json!([section("One.")]))]));
    folder.write("DESK.md", "# Mine\n");
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read("DESK.md").unwrap(), "# Mine\n");
}

#[test]
fn a_file_that_keela_made_for_an_entry_goes_away_with_it() {
    let folder = Folder::new("made");

    folder.apply(folder.plan(&[wanted(json!([server("files"), hook("a"), section("Hi.")]))]));
    folder.apply(folder.plan(&[wanted(json!([hook("a")]))]));

    let settings = folder.read(".desk/settings.json").unwrap();

    assert!(!settings.contains("mcp") && settings.contains("hooks"), "{settings}");
    assert_eq!(folder.read("DESK.md"), None);

    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".desk/settings.json"), None);

    // With something of a person in it, it stays.
    folder.apply(folder.plan(&[wanted(json!([server("files")]))]));

    let settings = folder.read(".desk/settings.json").unwrap();

    folder.write(".desk/settings.json", &settings.replacen('{', "{\n  \"mine\": 1,", 1));
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".desk/settings.json").unwrap(), "{\n  \"mine\": 1\n}\n");
}

#[test]
fn what_keela_did_not_write_stops_the_plan() {
    let folder = Folder::new("conflict");
    let setup = [wanted(json!([file("One."), server("files"), hook("a"), section("Be kind.")]))];

    let why = |plan: &Plan| {
        let notes = plan.conflicts.iter().map(|note| format!("{}: {}", note.path, note.why));

        notes.collect::<Vec<_>>().join("\n")
    };

    folder.write(".desk/a.md", "Mine.");
    folder.write(".desk/settings.json", "{ \"mcp\": { \"files\": { \"command\": \"mine\" } } }");

    let plan = folder.plan(&setup);

    assert_eq!(plan.conflicts.len(), 2, "{}", why(&plan));
    assert!(why(&plan).contains(".desk/a.md: it is there already, and Keela did not write it"));
    assert!(why(&plan).contains(".desk/settings.json: `mcp.files`: it is there already"));

    // The same by chance is no conflict, and does not become Keela's.
    fs::remove_file(folder.0.join("project/.desk/settings.json")).unwrap();
    folder.write(".desk/a.md", "One.");

    let plan = folder.plan(&setup);

    assert_eq!((why(&plan).as_str(), plan.notes.len()), ("", 1));

    folder.apply(plan);
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".desk/a.md").unwrap(), "One.");
}

/// What somebody changed: the name of each part, what overwriting does, and the lines that differ.
fn drifts(plan: &Plan) -> Vec<(String, Action, String)> {
    let short = |drift: &Drift| {
        let line = |line: &keela_host::DiffLine| {
            format!("{} {}", if line.is_new { '+' } else { '-' }, line.text)
        };

        let lines: Vec<_> = drift.diff.lines.iter().map(line).collect();

        (drift.part.name(), drift.action, lines.join("\n"))
    };

    plan.drift.iter().map(short).collect()
}

#[test]
fn what_somebody_changed_stays_until_somebody_overwrites_it() {
    use Action::{Change, Remove};

    let folder = Folder::new("drift");
    let path = ".desk/settings.json";
    let mine = "{\n  // Mine.\n  \"b\": 1, \"a\": [ 2,3 ]\n}\n";

    folder.write(path, mine);
    folder.write("DESK.md", "# Mine\n");

    let theme = |value: &str| entry(&["theme"], value);

    let setup = |text: &str, theme: Value| {
        [wanted(json!([file(text), server("files"), theme, section("Be kind.")]))]
    };

    folder.apply(folder.plan(&setup("One.\nTwo.\n", theme("dark"))));

    let edited =
        folder.read(path).unwrap().replace("\"command\": \"files\"", "\"command\":  \"other\"");

    folder.write(".desk/a.md", "One.\nMine.\n");
    folder.write(path, &edited);
    folder.write("DESK.md", &folder.read("DESK.md").unwrap().replace("kind", "rude"));

    // The rest changes, and each edit stays with what the setup has beside it.
    let second = setup("One.\nTwo.\n", theme("light"));

    let found = [
        (".desk/a.md".to_owned(), Change, "- Mine.\n+ Two.".to_owned()),
        (
            format!("{path}:mcp.files"),
            Change,
            "- files.command = \"other\"\n+ files.command = \"files\"".to_owned(),
        ),
        ("DESK.md:team".to_owned(), Change, "- Be rude.\n+ Be kind.".to_owned()),
    ];

    let plan = folder.plan(&second);

    assert_eq!(drifts(&plan), found);
    assert!(plan.drift.iter().all(|drift| !drift.is_overwritten));
    assert_eq!(changes(&plan), [(Change, path)]);

    folder.apply(plan);

    assert_eq!(folder.read(path).unwrap(), edited.replace("\"dark\"", "\"light\""));
    assert_eq!(folder.read(".desk/a.md").unwrap(), "One.\nMine.\n");
    assert!(folder.read("DESK.md").unwrap().contains("Be rude."));

    // Leaving it alone forgets nothing, and another name overwrites nothing.
    let plan = folder.plan_over("/team.keela", &second, None, &["DESK.md", ".desk"]);

    assert_eq!((drifts(&plan), plan.files.len()), (found.to_vec(), 0));

    // Only the part with that name changes, and nothing beside it.
    let name = format!("{path}:mcp.files");
    let plan = folder.plan_over("/team.keela", &second, None, &[&name]);

    assert_eq!(changes(&plan), [(Change, path)]);

    let chosen: Vec<_> = plan.drift.iter().map(|drift| drift.is_overwritten).collect();

    assert_eq!(chosen, [false, true, false]);

    folder.apply(plan);

    assert_eq!(drifts(&folder.plan(&second)).len(), 2);
    assert_eq!(folder.read(".desk/a.md").unwrap(), "One.\nMine.\n");

    // The same goes for what has to go away, of which a plan only says how long it is.
    let plan = folder.plan_over("/team.keela", &[], None, &["DESK.md:team"]);

    assert_eq!(
        drifts(&plan),
        [
            (".desk/a.md".to_owned(), Remove, String::new()),
            ("DESK.md:team".to_owned(), Remove, String::new()),
        ]
    );

    folder.apply(plan);

    assert_eq!(folder.read(path).unwrap(), mine);
    assert_eq!(folder.read("DESK.md").unwrap(), "# Mine\n");
    assert_eq!(folder.read(".desk/a.md").unwrap(), "One.\nMine.\n");
    assert_eq!(folder.1.borrow().owned(), [], "what stayed belongs to that person");
}

#[test]
fn nothing_new_goes_into_an_edit_that_leaves_the_setup() {
    let folder = Folder::new("drift-over");
    let path = ".desk/settings.json";
    let note = json!({ "section": { "path": path, "text": "Hi." } });
    let into_file = json!({ "section": { "path": ".desk/a.md", "text": "Hi." } });

    for (old, next, name, edited) in [
        (file("One."), into_file, ".desk/a.md", "Mine.".to_owned()),
        (entry(&["a"], "1"), entry(&["a", "b"], "2"), "a", "{ \"a\": { \"x\": 1 } }".to_owned()),
        (entry(&["a"], "1"), item(&["a", "b"], "2"), "a", "{ \"a\": { \"x\": 1 } }".to_owned()),
        (entry(&["a"], "1"), note, "a", "{ \"a\": \"mine\" }".to_owned()),
    ] {
        let (place, name) = match name {
            "a" => (path, format!("{path}:a")),
            name => (name, name.to_owned()),
        };

        folder.apply(folder.plan(&[wanted(json!([old]))]));
        folder.write(place, &edited);

        let next = [wanted(json!([next]))];
        let plan = folder.plan(&next);

        assert_eq!((plan.conflicts.len(), plan.files.len()), (1, 0), "{next:?}");

        // The conflict says it all, so the edit is not there once more.

        assert_eq!((plan.drift.len(), plan.changes.len()), (0, 0));

        let why = &plan.conflicts[0].why;

        assert!(why.contains("somebody changed it, and the setup has something new"), "{why}");
        assert!(why.contains(&format!("`--overwrite` with `{name}`")), "{why}");

        folder.apply(folder.plan_over("/team.keela", &next, None, &[&name]));

        assert_eq!(folder.plan(&next).unchanged, 1);

        folder.apply(folder.plan(&[]));

        assert_eq!(folder.read(place), None, "nothing of the edit is left");
    }
}

#[test]
fn a_file_with_something_in_the_way_is_not_an_edit_too() {
    let folder = Folder::new("drift-conflict");

    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([file("One."), entry(&["a"], "1")]))]));
    folder.write(".desk/a.md", "Mine.");
    folder.write(path, "{ \"a\": \"mine\", \"b\": \"mine\" }");

    let both = json!([file("One."), entry(&["a"], "1"), entry(&["b"], "2")]);
    let plan = folder.plan(&[wanted(both)]);
    let edits: Vec<_> = drifts(&plan).into_iter().map(|(name, ..)| name).collect();

    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(edits, [".desk/a.md"], "only the file without a conflict");
}

#[test]
fn an_item_that_the_setup_has_by_now_is_no_edit_of_another() {
    let folder = Folder::new("drift-coming");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([hook("a")]))]));
    folder.write(path, "{ \"hooks\": { \"stop\": [\"b\"] } }");

    let plan = folder.plan(&[wanted(json!([hook("a"), hook("b")]))]);

    assert_eq!((plan.drift.len(), plan.notes.len()), (0, 1), "{:?}", plan.notes);
    assert_eq!(changes(&plan), [(Action::Add, path)]);
}

#[test]
fn a_name_that_means_two_edits_overwrites_none() {
    let folder = Folder::new("drift-names");
    let path = ".desk/settings.json";
    let setup = [wanted(json!([entry(&["a.b", "c"], "1"), entry(&["a", "b.c"], "1")]))];

    folder.apply(folder.plan(&setup));

    let edited = folder.read(path).unwrap().replacen("\"1\"", "\"mine\"", 1);

    folder.write(path, &edited);

    assert_eq!(folder.plan(&setup).drift.len(), 1);

    // It would take the second one as well, once somebody changes that, too.
    let name = format!("{path}:a.b.c");
    let plan = folder.plan_over("/team.keela", &setup, None, &[&name]);

    assert_eq!(plan.files.len(), 0);

    assert!(
        plan.conflicts[0].why.contains(&format!("`{name}` is the name of more than one part")),
        "{:?}",
        plan.conflicts
    );
}

#[test]
fn an_edit_that_says_what_the_setup_has_by_now_is_no_drift() {
    let folder = Folder::new("caught-up");

    folder.apply(folder.plan(&[wanted(json!([file("One.")]))]));
    folder.write(".desk/a.md", "Two.");

    let plan = folder.plan(&[wanted(json!([file("Two.")]))]);

    assert_eq!((plan.drift.len(), plan.files.len(), plan.unchanged), (0, 0, 1));

    folder.apply(plan);
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".desk/a.md"), None);
}

#[test]
fn no_secret_is_in_a_difference() {
    let folder = Folder::new("drift-secrets");

    let paths = [
        (".desk/settings.json", "json"),
        (".desk/settings.toml", "toml"),
        (".desk/settings.yaml", "yaml"),
    ];

    let server = |path: &str, format: &str| {
        let value = json!({ "map": [
            ["command", { "text": "files" }],
            ["args", { "list": [{ "text": "--log" }, { "text": "all" }] }],
            ["env", { "map": [
                ["TOKEN", { "secret": [{ "text": "Bearer " }, { "secret": "TOKEN" }] }],
                ["LEVEL", { "text": "low" }]
            ] }]
        ] });

        json!({ "entry": { "path": path, "format": format, "key": ["mcp"], "value": value } })
    };

    let outputs: Vec<_> = paths.iter().map(|(path, format)| server(path, format)).collect();

    let ability = Ability {
        kind: AbilityKind::Server,
        name: "files".to_owned(),
        does: "runs `files`, where `TOKEN` is `Bearer ${TOKEN}`".to_owned(),
    };

    let setup = [Wanted {
        abilities: vec![ability],
        ..wanted(json!([outputs[0], outputs[1], outputs[2], file("Hello.\n")]))
    }];

    folder.apply(folder.plan(&setup));

    // One is in the place of the secret, and the others are where somebody could put one by mistake.
    let edits = [
        ("Bearer value of TOKEN", "pasted-by-hand"),
        ("\"low\"", "\"value of TOKEN\""),
        ("\"--log\"", "\"--token\""),
        ("\"all\"", "\"hidden-behind-1t\""),
    ];

    for (path, _) in paths {
        let text = folder.read(path).unwrap();
        let text = edits.iter().fold(text, |text, (old, new)| text.replace(old, new));

        let text = if path.ends_with("toml") {
            text + "\n[mcp.more]\nPIN = 1234\n"
        } else if path.ends_with("yaml") {
            text + "  more:\n    PIN: 1234\n"
        } else {
            text.replacen("\"command\"", "\"more\": { \"PIN\": 1234 },\n    \"command\"", 1)
        };

        folder.write(path, &text);
    }

    folder.write(".desk/a.md", "Use value of TOKEN here.\npassword = hunter2abc\nHello.\n");

    for wanted in [&setup[..], &[]] {
        let plan = folder.plan(wanted);

        assert_eq!(plan.drift.len(), 4);

        for drift in &plan.drift {
            let shown = format!("{drift:?}");

            for secret in ["pasted", "value of", "hidden-behind", "1234", "hunter2"] {
                assert!(!shown.contains(secret), "{secret}: {shown}");
            }
        }

        if wanted.is_empty() {
            continue;
        }

        for (_, _, lines) in drifts(&plan).iter().skip(1) {
            assert!(lines.contains("- mcp.env.TOKEN = [not shown]"), "{lines}");
            assert!(lines.contains("+ mcp.env.TOKEN = \"Bearer ${TOKEN}\""), "{lines}");
            assert!(lines.contains("- mcp.more.PIN = [not shown]"), "{lines}");
        }
    }
}

/// A secret counts wherever it is in a file, also in an item, which has no key of its own.
#[test]
fn a_secret_in_an_item_of_a_list_can_be_exposed_too() {
    let folder = Folder::new("exposed-item");

    let setup = [wanted(json!([{ "item": {
        "path": ".desk/settings.json", "format": "json", "key": ["hooks", "stop"],
        "value": { "map": [["token", { "secret": [{ "secret": "TOKEN" }] }]] }
    } }]))];

    let git = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(folder.0.join("project"))
        .status();

    assert!(git.unwrap().success());

    let is_said = |plan: &Plan| {
        plan.exposed
            .iter()
            .any(|one| one.path == ".desk/settings.json" && one.to == Exposure::Unignored)
    };

    let plan = folder.plan(&setup);

    assert!(is_said(&plan), "{:?}", plan.exposed);

    folder.apply(plan);

    assert!(is_said(&folder.plan(&setup)));
    assert!(!is_said(&folder.plan(&[wanted(json!([hook("find")]))])));
}

#[test]
fn a_variable_with_a_secret_is_changed_alone_and_never_shown() {
    let folder = Folder::new("drift-variables");
    let mine = "# Mine.\nexport MY_KEY='abc' # Old.\n";

    let entry = |key: &str, value: Value| json!({ "entry": { "path": ".env", "format": "env", "key": [key], "value": value } });

    let setup = [wanted(json!([
        entry("TOKEN", json!({ "secret": [{ "secret": "TOKEN" }] })),
        entry("PEOPLE", json!({ "text": "1,2" }))
    ]))];

    folder.write(".env", mine);
    folder.apply(folder.plan(&setup));

    let text = folder.read(".env").unwrap();

    assert_eq!(text, format!("{mine}TOKEN=\"value of TOKEN\"\nPEOPLE=1,2\n"));

    folder.write(".env", &text.replace("value of TOKEN", "pasted-by-hand").replace("1,2", "3"));

    let plan = folder.plan(&setup);

    assert_eq!(plan.drift.len(), 2);
    assert!(!format!("{:?}", plan.drift).contains("pasted"), "{:?}", plan.drift);

    folder.write(".env", &text);
    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".env").as_deref(), Some(mine));
}

#[test]
fn a_place_that_got_a_secret_is_never_shown() {
    let secret = || json!({ "secret": [{ "secret": "PIN" }] });
    let text = |text: &str| json!({ "text": text });

    let setup = |path: &str, format: &str, pin: Value, code: Value| {
        let value = json!({ "map": [
            ["env", { "map": [["PIN", pin], ["LEVEL", text("low")]] }],
            ["args", { "list": [text("--pin"), code] }]
        ] });

        let entry = json!({ "entry": {
            "path": path, "format": format, "key": ["mcp"], "value": value
        } });

        [wanted(json!([entry]))]
    };

    for (path, format) in [("a.json", "json"), ("a.toml", "toml"), ("a.yaml", "yaml")] {
        let folder = Folder::new("drift-places");

        folder.apply(folder.plan(&setup(path, format, secret(), secret())));

        // In the list, the edit moves the secret to a place where the setup has none.
        let edited = folder.read(path).unwrap().replace("low", "high");
        let edited = edited.replace("\"--pin\"", "\"value of PIN\"");

        folder.write(path, &edited.replace("value of PIN", "0ld"));

        // The setup has no secret any more, or has another value for it.
        for next in [
            setup(path, format, text("none"), text("none")),
            setup(path, format, secret(), secret()),
        ] {
            let plan = folder.plan(&next);
            let lines = &drifts(&plan)[0].2;

            assert!(!lines.contains("0ld"), "{lines}");
            assert!(lines.contains("- mcp.env.PIN = [not shown]"), "{lines}");
            assert!(lines.contains("- mcp.args[0] = [not shown]"), "{lines}");
            assert!(lines.contains("- mcp.env.LEVEL = [not shown]"), "{lines}");

            // It stays covered as long as the edit stays.
            folder.apply(plan);
        }

        let places = folder.1.borrow().owned()[0].secrets.clone();

        let places: Vec<_> = places.iter().map(|place| place.join(".")).collect();

        assert_eq!(places, ["args", "env.PIN"]);
    }
}

#[test]
fn a_secret_that_moved_is_not_shown_wherever_it_is() {
    let path = "a.json";

    let entry = |value: Value| {
        let entry = json!({ "entry": {
            "path": path, "format": "json", "key": ["mcp"], "value": value
        } });

        [wanted(json!([entry]))]
    };

    let text = |text: &str| json!({ "text": text });
    let secret = || json!({ "secret": [{ "secret": "PIN" }] });
    let env = |env: Value| entry(json!({ "map": [["env", env], ["LEVEL", text("low")]] }));
    let one = |key: &str, value: Value| env(json!({ "map": [[key, value]] }));

    let two = |pin: Value| env(json!({ "map": [["PIN", pin], ["CODE", text("none")]] }));

    // What the setup has by now, and what somebody made of the entry.
    let cases = [
        (env(text("none")), json!({ "env": "PIN=0ld", "LEVEL": "low" })),
        (env(json!({ "list": [text("none")] })), json!({ "env": ["0ld"], "LEVEL": "low" })),
        (one("CODE", text("none")), json!({ "env": { "CODE": "0ld" }, "LEVEL": "low" })),
        (one("PIN", text("none")), json!({ "env": { "PIN": "none" }, "LEVEL": "0ld" })),
        (one("PIN", text("none")), json!({ "env": {}, "LEVEL": "0ld" })),
        (one("PIN", secret()), json!({ "env": { "PIN": "low" }, "LEVEL": "0ld" })),
        (two(secret()), json!({ "env": { "PIN": "x", "CODE": "0ld" }, "LEVEL": "low" })),
        (entry(text("none")), json!("PIN=0ld")),
        (entry(json!({ "list": [text("none")] })), json!(["0ld"])),
    ];

    for (index, (next, found)) in cases.into_iter().enumerate() {
        let folder = Folder::new("drift-moved");

        folder.apply(folder.plan(&one("PIN", secret())));
        folder.write(path, &json!({ "mcp": found }).to_string());

        let plan = folder.plan(&next);
        let lines = &drifts(&plan)[0].2;

        assert!(lines.contains("[not shown]") && !lines.contains("0ld"), "{index}: {lines}");
    }

    // With each secret where it belongs, everything else can be read.
    let folder = Folder::new("drift-moved");

    folder.apply(folder.plan(&two(secret())));

    let edited = folder.read(path).unwrap().replace("none", "mine").replace("low", "high");

    folder.write(path, &edited);

    let lines = &drifts(&folder.plan(&two(secret())))[0].2;

    assert!(lines.contains("- mcp.env.CODE = \"mine\""), "{lines}");
    assert!(lines.contains("- mcp.LEVEL = \"high\""), "{lines}");
}

#[test]
fn a_secret_that_somebody_typed_in_is_not_shown() {
    let folder = Folder::new("drift-typed");
    let path = ".desk/settings.json";
    let words = |words: &[&str]| words.iter().map(|word| json!({ "text": word })).collect();

    let setup = |args: Vec<Value>| {
        let value = json!({ "map": [["args", { "list": args }], ["PASSWORD", { "text": "x" }]] });

        let entry = json!({ "entry": {
            "path": path, "format": "json", "key": ["mcp"], "value": value
        } });

        [wanted(json!([entry]))]
    };

    let setup = setup(words(&["--name", "one", "two"]));

    folder.apply(folder.plan(&setup));

    for args in [
        ["--token", "abcdefghij", "two"],
        ["--password", "hunter2", "two"],
        ["--key", "hunter2", "two"],
        ["--password=hunter2", "one", "two"],
        ["--header", "X-Token: hunter2", "two"],
    ] {
        let text = json!({ "mcp": { "args": args, "PASSWORD": "hunter2" } }).to_string();

        folder.write(path, &text);

        let lines = &drifts(&folder.plan(&setup))[0].2;

        assert!(!lines.contains("hunter2") && !lines.contains("abcdefghij"), "{lines}");
        assert!(lines.contains("- mcp.args[0] = "), "{lines}");
    }
}

#[test]
fn a_hook_that_somebody_changed_is_not_there_twice() {
    let folder = Folder::new("drift-item");

    let path = ".desk/settings.json";
    let setup = [wanted(json!([hook("a"), hook("b")]))];

    folder.apply(folder.plan(&setup));
    folder.write(path, &folder.read(path).unwrap().replace("\"a\"", "\"a --loud\""));

    let edited = folder.read(path).unwrap();
    let plan = folder.plan(&setup);

    assert_eq!(
        drifts(&plan),
        [(format!("{path}:hooks.stop"), Action::Add, "+ stop = \"a\"".to_owned())]
    );

    folder.apply(plan);

    assert_eq!(folder.read(path).unwrap(), edited);

    folder.apply(folder.plan_over(
        "/team.keela",
        &setup,
        None,
        &[".desk/settings.json:hooks.stop"],
    ));

    let both = folder.read(path).unwrap();

    assert!(both.contains("\"a --loud\"") && both.contains("\"a\""), "{both}");
    assert_eq!(folder.plan(&setup).unchanged, 2);

    // Without another item, it is only gone, and comes back.
    folder.write(path, "{ \"hooks\": { \"stop\": [\"b\"] } }");

    let plan = folder.plan(&setup);

    assert_eq!((plan.drift.len(), plan.notes.len()), (0, 0));
    assert_eq!(changes(&plan), [(Action::Add, path)]);
}

fn tickets(does: &str) -> Ability {
    Ability { kind: AbilityKind::Server, name: "tickets".to_owned(), does: does.to_owned() }
}

fn able(outputs: Value, abilities: &[Ability]) -> [Wanted; 1] {
    [Wanted { abilities: abilities.to_vec(), ..wanted(outputs) }]
}

/// What a plan says about the abilities: the action, what each does, what it did, and whether an edit makes
/// that unsure.
fn asked(plan: &Plan) -> Vec<(Action, &str, Option<&str>, bool)> {
    let mut found = Vec::new();

    for one in &plan.abilities {
        found.push((one.action, one.ability.does.as_str(), one.before.as_deref(), one.is_unsure));
    }

    found
}

#[test]
fn what_an_edit_holds_up_is_asked_about_again() {
    let folder = Folder::new("drift-able");
    let path = ".desk/settings.json";

    let setup =
        |command: &str| able(json!([server(command)]), &[tickets(&format!("runs `{command}`"))]);

    folder.apply(folder.plan(&setup("one")));
    folder.write(path, &folder.read(path).unwrap().replace("\"one\"", "\"mine\""));

    assert_eq!(asked(&folder.plan(&setup("one"))), []);

    let plan = folder.plan(&setup("two"));

    // The edited server can still do what the old one did.

    assert_eq!(asked(&plan), [(Action::Change, "runs `two`", Some("runs `one`"), true)]);

    folder.apply(plan);

    // Somebody agreed, and nothing else happens as long as the edit stays.
    let plan = folder.plan(&setup("two"));

    assert_eq!((asked(&plan), plan.changes.len()), (vec![], 0));

    folder.apply(plan);

    // Only now it can run for the first time.
    let name = ".desk/settings.json:mcp.files";
    let plan = folder.plan_over("/team.keela", &setup("two"), None, &[name]);

    assert_eq!(asked(&plan), [(Action::Add, "runs `two`", None, true)]);

    folder.apply(plan);

    assert_eq!(asked(&folder.plan(&setup("two"))), []);
}

#[test]
fn what_went_away_beside_an_edit_is_asked_about_when_it_comes_back() {
    let folder = Folder::new("drift-back");
    let can = [tickets("runs `files`")];

    folder.apply(folder.plan(&able(json!([file("One."), server("files")]), &can)));
    folder.write(".desk/a.md", "Mine.");

    let without = able(json!([file("Two.")]), &[]);
    let plan = folder.plan(&without);

    assert_eq!(asked(&plan), [(Action::Remove, "runs `files`", None, true)]);

    folder.apply(plan);

    assert_eq!(folder.read(".desk/settings.json"), None);

    // It is gone, and nobody has to hear that twice.

    assert_eq!(asked(&folder.plan(&without)), []);

    let with = able(json!([file("Two."), server("files")]), &can);
    let plan = folder.plan(&with);

    assert_eq!(asked(&plan), [(Action::Add, "runs `files`", None, false)]);

    folder.apply(plan);

    assert_eq!(asked(&folder.plan(&with)), [], "it is there, and somebody agreed");
}

#[test]
fn rights_that_grow_shrink_and_grow_beside_an_edit_are_asked_about_each_time() {
    let folder = Folder::new("drift-wide");

    // Another text for each, because the agent has to know what it may do.
    let setup = |text: &str, does: &str| {
        able(json!([file(text), entry(&["tools"], does)]), &[tickets(does)])
    };

    folder.apply(folder.plan(&setup("One.", "wide")));
    folder.write(".desk/a.md", "Mine.");

    for (text, does, before) in [("Two.", "narrow", "wide"), ("Three.", "wide", "narrow")] {
        let plan = folder.plan(&setup(text, does));

        assert_eq!(asked(&plan), [(Action::Change, does, Some(before), true)]);

        folder.apply(plan);

        assert_eq!(asked(&folder.plan(&setup(text, does))), []);
    }
}

/// Changes something, and gives the setup that comes next.
type Way<'w> = &'w dyn Fn(&Folder) -> [Wanted; 1];

#[test]
fn what_an_edit_held_up_is_asked_about_wherever_it_comes_from() {
    let path = ".desk/settings.json";
    let can = [tickets("runs `two`")];
    let one = able(json!([file("One."), server("one")]), &[tickets("runs `one`")]);
    let two = able(json!([file("One."), server("two")]), &can);

    // Each way in which the held one can come: written again, and in another place of the setup.
    let deleted = |folder: &Folder| {
        fs::remove_file(folder.0.join("project").join(path)).unwrap();
        two.clone()
    };

    let restored = |folder: &Folder| {
        folder.write(path, &folder.read(path).unwrap().replace("\"mine\"", "\"one\""));
        two.clone()
    };

    let moved = |_: &Folder| able(json!([file("Runs two."), server("two")]), &can);

    let dropped = |_: &Folder| {
        able(json!([file("One."), { "file": { "path": ".desk/b.md", "text": "two" } }]), &can)
    };

    let ways: [Way<'_>; 4] = [&deleted, &restored, &moved, &dropped];

    for (index, way) in ways.into_iter().enumerate() {
        let folder = Folder::new("drift-ways");

        folder.apply(folder.plan(&one));
        folder.write(path, &folder.read(path).unwrap().replace("\"one\"", "\"mine\""));
        folder.apply(folder.plan(&two));

        let next = way(&folder);
        let plan = folder.plan(&next);

        assert_eq!(asked(&plan), [(Action::Add, "runs `two`", None, true)], "{index}");

        folder.apply(plan);

        assert_eq!(asked(&folder.plan(&next)), [], "{index}");
    }
}

#[test]
fn an_edit_that_leaves_the_setup_can_still_do_what_it_could() {
    let folder = Folder::new("drift-leaves");
    let path = ".desk/settings.json";
    let both = json!([server("files"), hook("a")]);

    folder.apply(folder.plan(&able(both.clone(), &[tickets("runs `files`")])));

    let before = folder.read(path).unwrap();

    for (old, new) in [("\"files\"", "\"files\""), ("\"TOKEN\"", "\"MINE\""), ("\"a\"", "\"b\"")] {
        folder.write(path, &before.replace(old, new));

        assert_eq!(
            asked(&folder.plan(&[])),
            [(Action::Remove, "runs `files`", None, old != new)],
            "{new}"
        );
    }
}

#[test]
fn an_edit_of_a_shared_part_leaves_it_with_both_targets() {
    let folder = Folder::new("drift-share");

    let both = |text: &str| [wanted(json!([section(text)])), for_paper(json!([section(text)]))];

    folder.apply(folder.plan(&both("Be kind.")));
    folder.write("DESK.md", &folder.read("DESK.md").unwrap().replace("kind", "rude"));

    let before = folder.1.borrow().owned().to_vec();

    folder.apply(folder.plan(&both("Be brief.")));

    assert_eq!(folder.1.borrow().owned(), before);

    folder.apply(folder.plan_of("/team.keela", &both("Be kind.")[1..], Some("paper")));

    assert_eq!(folder.1.borrow().owned(), before);
}

#[test]
fn two_setups_share_a_file_and_never_a_place() {
    let folder = Folder::new("two");

    folder.apply(folder.plan(&[wanted(json!([server("files"), hook("a")]))]));

    let other = json!({ "entry": {
        "path": ".desk/settings.json", "format": "json", "key": ["mcp", "other"],
        "value": { "text": "x" }
    } });

    folder.apply(folder.plan_of("/other.keela", &[wanted(json!([other, hook("b")]))], None));

    for outputs in [
        json!([server("files")]),
        json!([{ "file": { "path": ".desk/settings.json", "text": "" } }]),
        json!([{ "entry": {
            "path": ".desk/settings.json", "format": "json", "key": ["mcp"], "value": { "text": "" }
        } }]),
    ] {
        let plan = folder.plan_of("/other.keela", &[wanted(outputs)], None);

        assert_eq!(plan.conflicts.len(), 1);

        let why = &plan.conflicts[0].why;

        assert!(why.starts_with("the setup /team.keela has "), "{why}");

        assert!(
            why.contains(" for `desk` already. Remove it there first. When it is gone there"),
            "{why}"
        );
    }

    folder.apply(folder.plan(&[]));

    let settings = folder.read(".desk/settings.json").unwrap();

    assert!(settings.contains("other") && settings.contains("\"b\""), "{settings}");

    folder.apply(folder.plan_of("/other.keela", &[], None));

    assert_eq!(folder.read(".desk/settings.json"), None);
}

#[test]
fn only_one_target_changes_when_somebody_chose_it() {
    let folder = Folder::new("only");
    let desk = wanted(json!([file("One.")]));

    let paper = Wanted {
        target: "paper".to_owned(),
        ..wanted(json!([{ "file": { "path": ".paper/a.md", "text": "One." } }]))
    };

    folder.apply(folder.plan(&[desk, paper]));

    let plan = folder.plan_of("/team.keela", &[], Some("paper"));

    assert_eq!(changes(&plan), [(Action::Remove, ".paper/a.md")]);
}

#[test]
fn a_secret_without_a_value_is_named_and_never_compared() {
    let folder = Folder::new("missing");

    let server = |name: &str| {
        let text = server("files").to_string().replace("\"TOKEN\"}]", &format!("\"{name}\"}}]"));

        [wanted(json!([serde_json::from_str::<Value>(&text).unwrap()]))]
    };

    folder.apply(folder.plan(&server("TOKEN")));

    let plan = folder.plan(&server("MISSING"));

    assert!(plan.missing.contains("MISSING"));
    assert_eq!(changes(&plan), [(Action::Change, ".desk/settings.json")]);
}

#[test]
fn abilities_are_added_changed_and_removed_with_their_setup() {
    let folder = Folder::new("able");

    let setup = |abilities: &[(AbilityKind, &str, &str)]| {
        let ability = |(kind, name, does): &(AbilityKind, &str, &str)| Ability {
            kind: *kind,
            name: (*name).to_owned(),
            does: (*does).to_owned(),
        };

        let abilities = abilities.iter().map(ability).collect();

        [Wanted { abilities, ..wanted(json!([file("One.")])) }]
    };

    let short = |plan: &Plan| {
        let change = |one: &keela_host::AbilityChange| {
            format!("{:?} {} {:?}", one.action, one.ability.name, one.before)
        };

        plan.abilities.iter().map(change).collect::<Vec<_>>()
    };

    let plan = folder.plan(&setup(&[
        (AbilityKind::Hook, "log", "runs `a`"),
        (AbilityKind::Server, "log", "runs `b`"),
    ]));

    assert_eq!(short(&plan), ["Add log None", "Add log None"]);

    folder.apply(plan);

    // It can do something else now, although no file is different.
    let plan = folder.plan(&setup(&[(AbilityKind::Hook, "log", "runs `c`")]));

    assert_eq!(short(&plan), ["Change log Some(\"runs `a`\")", "Remove log None"]);
    assert_eq!(plan.unchanged, 1);

    folder.apply(plan);

    assert_eq!(short(&folder.plan(&[])), ["Remove log None"]);
}

#[test]
fn a_path_that_leads_elsewhere_is_never_read_or_written() {
    let folder = Folder::new("path");
    let setup = [wanted(json!([file("One.")]))];

    let why = || {
        let plan = folder.plan(&setup);

        assert_eq!((plan.conflicts.len(), plan.files.len()), (1, 0));
        plan.conflicts[0].why.clone()
    };

    folder.write(".desk", "a file");

    assert!(why().contains(".desk is a file, and has to be a folder"), "{}", why());

    fs::remove_file(folder.0.join("project/.desk")).unwrap();
    fs::create_dir_all(folder.0.join("project/.desk/a.md")).unwrap();

    assert!(why().contains("it is no file"), "{}", why());

    fs::remove_dir_all(folder.0.join("project/.desk")).unwrap();
    fs::create_dir_all(folder.0.join("project/.desk")).unwrap();
    fs::write(folder.0.join("project/.desk/a.md"), [0xff]).unwrap();

    assert!(why().contains("it is no text"), "{}", why());

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        fs::remove_dir_all(folder.0.join("project/.desk")).unwrap();
        fs::create_dir_all(folder.0.join("project/real")).unwrap();
        symlink("real", folder.0.join("project/.desk")).unwrap();

        assert!(why().contains(".desk is a link"), "{}", why());

        // Also the file itself, and a link to nothing, which would come to life where it leads.
        fs::remove_file(folder.0.join("project/.desk")).unwrap();
        fs::create_dir_all(folder.0.join("project/.desk")).unwrap();
        fs::write(folder.0.join("outside.md"), "Mine.").unwrap();

        for to in ["../../outside.md", "../../nothing.md", "/etc/hostname", "b.md"] {
            symlink(to, folder.0.join("project/.desk/a.md")).unwrap();

            assert!(why().contains(".desk/a.md is a link"), "{to}: {}", why());

            fs::remove_file(folder.0.join("project/.desk/a.md")).unwrap();
        }

        assert_eq!(fs::read_to_string(folder.0.join("outside.md")).unwrap(), "Mine.");
        assert!(!folder.0.join("nothing.md").exists());
    }
}

#[test]
fn a_path_that_leads_out_stops_everything() {
    let folder = Folder::new("out");

    let outside = folder.0.join("outside.md").display().to_string();

    let paths = [
        "../outside.md",
        ".desk/../../outside.md",
        ".desk/../a.md",
        "..",
        "/outside.md",
        &outside,
        "..\\outside.md",
        ".desk\\..\\..\\outside.md",
        "C:\\outside.md",
        "C:/outside.md",
        "C:outside.md",
        "\\\\server\\share\\a.md",
        "//server/share/a.md",
        "\\\\?\\C:\\outside.md",
        ".desk/a.md:stream",
        ".desk/nul",
        ".desk/a.md.",
        "~/outside.md",
    ];

    for path in paths {
        let output = json!({ "file": { "path": path, "text": "One." } });
        let plan = folder.plan(&[wanted(json!([file("Fine."), output]))]);

        assert_eq!(plan.conflicts.len(), 1, "{path}");
        assert!(plan.conflicts[0].why.contains("it leads out of the folder"), "{path}");

        // What is fine beside it does not happen either.
        let root = folder.0.join("project");

        assert!(apply(&root, &plan, &mut folder.1.borrow_mut()).is_err());
        assert_eq!(fs::read_dir(root).unwrap().count(), 0, "{path}");
        assert!(!folder.0.join("outside.md").exists(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_can_no_longer_run_is_a_change() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("bit");

    let script = |is_executable: bool| {
        let output = json!({ "file": {
            "path": ".desk/a.sh", "text": "x", "is_executable": is_executable
        } });

        [wanted(json!([output]))]
    };

    folder.apply(folder.plan(&script(false)));

    let plan = folder.plan(&script(true));

    assert_eq!(changes(&plan), [(Action::Change, ".desk/a.sh")]);
    assert!(plan.files[0].is_executable);

    let path = folder.0.join("project/.desk/a.sh");

    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(folder.plan(&script(true)).unchanged, 1);
}

fn entry(key: &[&str], value: &str) -> Value {
    json!({ "entry": {
        "path": ".desk/settings.json", "format": "json", "key": key, "value": { "text": value }
    } })
}

fn item(key: &[&str], value: &str) -> Value {
    json!({ "item": {
        "path": ".desk/settings.json", "format": "json", "key": key, "value": { "text": value }
    } })
}

fn for_paper(outputs: Value) -> Wanted {
    Wanted { target: "paper".to_owned(), ..wanted(outputs) }
}

#[test]
fn a_part_that_somebody_took_or_changed_does_not_hold_up_the_rest() {
    let folder = Folder::new("taken");

    let path = ".desk/settings.json";

    // The part is gone, and what Keela made around it is still there.
    for (left, after) in [
        ("{ \"mcp\": {} }", None),
        ("{ \"mcp\": { \"files\": \"mine\" } }", Some("{ \"mcp\": { \"files\": \"mine\" } }")),
        ("{ \"other\": 1 }", Some("{ \"other\": 1 }")),
    ] {
        folder.apply(folder.plan(&[wanted(json!([server("files")]))]));
        folder.write(path, left);

        let plan = folder.plan(&[]);

        assert_eq!(plan.changes.is_empty(), plan.files.is_empty(), "every change is shown: {left}");

        folder.apply(plan);

        assert_eq!(folder.read(path).as_deref(), after, "{left}");
        assert_eq!(folder.1.borrow().owned(), []);

        let _ = fs::remove_file(folder.0.join("project").join(path));
    }

    // Without the whole file, everything is made again.
    folder.apply(folder.plan(&[wanted(json!([hook("a"), hook("c")]))]));

    fs::remove_file(folder.0.join("project").join(path)).unwrap();

    let plan = folder.plan(&[wanted(json!([hook("c")]))]);

    assert_eq!(changes(&plan), [(Action::Add, path)]);

    folder.apply(plan);

    assert!(folder.read(path).unwrap().contains("\"c\""));

    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(path), None);
}

#[test]
fn a_part_can_become_one_of_another_kind() {
    let folder = Folder::new("kinds");
    let path = ".desk/settings.json";

    // An item that was inside of a whole entry of Keela is not one of the person.
    let list = json!({ "entry": {
        "path": path, "format": "json", "key": ["m"], "value": { "list": [{ "text": "3" }, { "text": "4" }] }
    } });

    let whole = json!({ "file": { "path": path, "text": "{}" } });
    let note = json!({ "section": { "path": path, "text": "x" } });

    let kinds = [
        entry(&["m", "x"], "1"),
        entry(&["m"], "2"),
        item(&["m"], "3"),
        item(&["m", "x"], "4"),
        entry(&["m", "x", "y"], "5"),
        list,
        whole,
        note,
    ];

    for first in &kinds {
        for second in &kinds {
            for is_deleted in [false, true] {
                folder.apply(folder.plan(&[wanted(json!([first]))]));

                if is_deleted {
                    fs::remove_file(folder.0.join("project").join(path)).unwrap();
                }

                folder.apply(folder.plan(&[wanted(json!([second]))]));

                assert_eq!(folder.plan(&[wanted(json!([second]))]).unchanged, 1);

                folder.apply(folder.plan(&[]));

                assert_eq!(folder.read(path), None, "{first} {second}");
            }
        }
    }
}

#[test]
fn two_targets_can_share_a_part_and_not_a_place() {
    let folder = Folder::new("share");
    let parts = || json!([section("Be kind."), server("files"), hook("a")]);

    let able = |wanted: Wanted| {
        let ability =
            Ability { kind: AbilityKind::Hook, name: "a".to_owned(), does: "runs `a`".to_owned() };

        Wanted { abilities: vec![ability], ..wanted }
    };

    let both = [able(wanted(parts())), able(for_paper(parts()))];
    let plan = folder.plan(&both);

    assert_eq!((plan.changes.len(), plan.abilities.len()), (3, 2));
    assert!(plan.notes[0].why.contains("`desk` and `paper` share a part of it"));

    folder.apply(plan);

    let plan = folder.plan(&both);

    assert_eq!((plan.changes.len(), plan.abilities.len(), plan.unchanged), (0, 0, 3));

    // Another plan for one of them alone sees what the other has.
    let plan = folder.plan_of("/team.keela", &both[1..], Some("paper"));

    assert_eq!((plan.changes.len(), plan.conflicts.len()), (0, 0));

    // Alone, the first one can neither take it away nor change it for the other one.
    let rude = [able(wanted(json!([section("Be rude."), server("files"), hook("a")])))];
    let plan = folder.plan_of("/team.keela", &rude, Some("desk"));

    assert!(plan.conflicts[0].why.contains("this setup has it for `paper` already"));
    assert_eq!(plan.abilities, [], "nobody knows while something is in the way");

    let plan = folder.plan_of("/team.keela", &[], Some("desk"));

    assert_eq!((plan.changes.len(), plan.files.len(), plan.abilities.len()), (0, 0, 1));
    assert!(plan.owned.iter().all(|one| one.target == "paper" && one.shared_with.is_empty()));

    let plan = folder.plan_of("/team.keela", &both[..1], Some("desk"));

    assert_eq!(plan.owned, folder.1.borrow().owned());

    // Either of them brings back what is missing, whoever has it in the record.
    fs::remove_file(folder.0.join("project/DESK.md")).unwrap();

    let plan = folder.plan_of("/team.keela", &both[1..], Some("paper"));

    assert_eq!(changes(&plan), [(Action::Add, "DESK.md")]);

    folder.apply(plan);

    assert!(
        folder
            .1
            .borrow()
            .owned()
            .iter()
            .all(|one| { one.target == "desk" && one.shared_with.contains("paper") })
    );

    // What only the second one still needs stays, and is its own from now on.
    let plan = folder.plan(&both[1..]);

    assert_eq!((plan.changes.len(), plan.files.len(), plan.unchanged), (0, 0, 3));

    folder.apply(plan);

    assert!(folder.1.borrow().owned().iter().all(|owned| owned.target == "paper"));

    let plan = folder
        .plan(&[wanted(json!([section("Be kind.")])), for_paper(json!([section("Be rude.")]))]);

    assert!(plan.conflicts[0].why.contains("need something else in the same place"));

    // An item of another setup is not the person's.
    let plan = folder.plan_of("/other.keela", &[wanted(json!([hook("a")]))], None);

    let why = &plan.conflicts[0].why;

    assert_eq!(
        why,
        "the setup /team.keela has `hooks.stop` for `paper` already. Remove it there first. When it is gone \
             there, somebody changed it, and `keela plan` with that setup says what to do"
    );
}

#[test]
fn a_name_that_cannot_be_used_stops_the_plan() {
    let folder = Folder::new("names");
    let root = folder.0.join("project");
    let setup = [wanted(json!([section("Be kind.")]))];

    let request = PlanRequest {
        root: &root,
        is_home: false,
        source: "/con.keela",
        section: "con",
        wanted: &setup,
        only: None,
        overwrite: &BTreeSet::new(),
        is_unread: &|_| false,
        is_end: false,
    };

    let plan = plan(&request, &folder.1.borrow(), |_| None).unwrap();

    assert!(plan.conflicts[0].why.contains("cannot mark its section"));

    // The same file on some systems, and a file where a folder has to be.
    folder.apply(folder.plan(&[wanted(json!([file("One.")]))]));

    for path in [".desk/A.md", ".desk/a.md/b.md", ".desk"] {
        let plan = folder.plan(&[wanted(json!([{ "file": { "path": path, "text": "One." } }]))]);

        assert!(plan.conflicts[0].why.contains("Keela wrote .desk/a.md for this setup"), "{path}");
    }
}

#[test]
fn the_same_value_in_another_order_is_shared_too() {
    let folder = Folder::new("order");

    let item = |names: [&str; 2]| {
        let value = names.map(|name| json!([name, { "text": name }]));

        json!([{ "item": {
            "path": ".desk/settings.json", "format": "json", "key": ["m"], "value": { "map": value }
        } }])
    };

    let both = [wanted(item(["a", "b"])), for_paper(item(["b", "a"]))];

    folder.apply(folder.plan(&both));

    assert!(folder.1.borrow().owned()[0].shared_with.contains("paper"));
    assert!(folder.plan_of("/team.keela", &[], Some("desk")).files.is_empty());
}

#[cfg(unix)]
#[test]
fn one_target_cannot_make_a_shared_file_run_for_another() {
    let folder = Folder::new("shared-bit");

    let script = |is_executable: bool| json!([{ "file": { "path": "a.sh", "text": "x", "is_executable": is_executable } }]);

    folder.apply(folder.plan(&[wanted(script(false)), for_paper(script(false))]));

    for (target, setup) in [("desk", wanted(script(true))), ("paper", for_paper(script(true)))] {
        let plan = folder.plan_of("/team.keela", &[setup], Some(target));

        assert!(plan.conflicts[0].why.contains("Plan both together"), "{target}");
    }
}

/// A small generator, so that a failure comes back with the same number.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, most: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) % most
    }
}

#[test]
fn any_order_of_setups_and_edits_can_be_undone() {
    let path = ".desk/settings.json";
    let mine = "{\n  \"mine\": 1,\n  \"m\": { \"z\": [\"own\"] }\n}\n";

    for seed in 0..150 {
        let folder = Folder::new("random");
        let mut dice = Dice(seed);
        let is_there = dice.roll(2) == 0;
        let is_edited = dice.roll(2) == 0;

        if is_there {
            folder.write(path, mine);
            folder.write("DESK.md", "# Mine\n");
        }

        for _ in 0..6 {
            let (source, own) =
                [("/one.keela", "one"), ("/two.keela", "two")][dice.roll(2) as usize];

            let mut pick = || {
                let value = dice.roll(3).to_string();
                let text = format!("{own}{value}");

                let all = [
                    entry(&["m", own], &value),
                    entry(&["m", own, "deep"], &value),
                    item(&["m", own], &value),
                    item(&["m", "z"], &text),
                    item(&["m", "z"], &format!("{text}b")),
                    entry(&[own], &value),
                    json!({ "file": { "path": format!(".desk/{own}.md"), "text": text } }),
                ];

                let mut chosen: Vec<_> = all.into_iter().filter(|_| dice.roll(2) == 0).collect();

                // The first three are in the way of each other.
                let is_m = |part: &Value| part.to_string().contains(&format!("[\"m\",\"{own}\""));
                let mut has_m = false;

                chosen.retain(|part| !is_m(part) || !std::mem::replace(&mut has_m, true));
                json!(chosen)
            };

            let setup = [wanted(pick())];
            let plan = folder.plan_of(source, &setup, None);

            if !is_edited {
                assert_eq!(plan.conflicts, [], "{seed}");
            }

            assert_eq!(plan.changes.is_empty(), plan.files.is_empty(), "{seed}");

            if plan.conflicts.is_empty() {
                folder.apply(plan);

                let again = folder.plan_of(source, &setup, None);

                assert_eq!((again.changes, again.conflicts, again.files), (vec![], vec![], vec![]));
            }

            if is_edited && dice.roll(2) == 0 {
                match folder.read(path) {
                    Some(text) if dice.roll(2) == 0 => {
                        folder.write(path, &text.replace("\"1\"", "\"edited\""));
                    }

                    Some(_) => fs::remove_file(folder.0.join("project").join(path)).unwrap(),

                    None => {}
                }
            }
        }

        // Whatever happened, a setup can always go away.
        for source in ["/one.keela", "/two.keela"] {
            folder.apply(folder.plan_of(source, &[], None));
        }

        assert_eq!(folder.1.borrow().owned(), [], "{seed}");

        if !is_edited && !is_there {
            assert_eq!(fs::read_dir(folder.0.join("project")).unwrap().count(), 0, "{seed}");
        }

        if !is_edited {
            assert_eq!(folder.read(path).as_deref(), is_there.then_some(mine), "{seed}");
            assert_eq!(folder.read("DESK.md").as_deref(), is_there.then_some("# Mine\n"));
        }
    }
}

/// Why nothing can happen, one line for each thing in the way.
fn in_the_way(plan: &Plan) -> Vec<String> {
    plan.conflicts.iter().map(|note| format!("{}: {}", note.path, note.why)).collect()
}

#[test]
fn one_plan_names_everything_that_is_in_the_way() {
    let folder = Folder::new("all-conflicts");
    let path = ".desk/settings.json";

    folder.apply(folder.plan_of("/other.keela", &[wanted(json!([entry(&["o"], "1")]))], None));

    let text = folder.read(path).unwrap();
    let mine = "{\n  \"a\": \"mine\", \"b\": \"1\", \"c\": { \"x\": 1 }, \"l\": 1,";

    folder.write(path, &text.replacen('{', mine, 1));
    folder.write(".desk/a.md", "Mine.");

    let parts = || {
        vec![
            entry(&["a"], "1"),
            entry(&["b"], "1"),
            entry(&["c"], "1"),
            entry(&["d"], "1"),
            entry(&["o"], "1"),
            item(&["l"], "1"),
        ]
    };

    let plan = folder.plan(&[wanted(json!([parts(), vec![file("One.")]].concat()))]);

    assert_eq!(
        in_the_way(&plan),
        [
            ".desk/a.md: it is there already, and Keela did not write it. Bring what the setup lacks of it into \
             the setup, and then move it away",
            ".desk/settings.json: the setup /other.keela has `o` for `desk` already. Remove it there first. When it is gone \
             there, somebody changed it, and `keela plan` with that setup says what to do",
            ".desk/settings.json: `l` is no list, so nothing can be added to it. Change it, and try again",
            ".desk/settings.json: `a`: it is there already, and Keela did not write it. The setup has something \
             else for `a`. Move it away, or bring that into the setup if it has a place for it",
            ".desk/settings.json: `c`: it is there already, and Keela did not write it. The setup has something \
             else for `c`. Move it away, or bring that into the setup if it has a place for it",
        ]
    );

    assert_eq!((plan.changes.len(), plan.files.len()), (0, 0));

    assert!(plan.differs(false), "also when nothing in it can be done");

    // What is wrong with the whole file is said once.
    folder.write(path, "{ broken");

    assert_eq!(folder.plan(&[wanted(json!(parts()[..4]))]).conflicts.len(), 1);

    // Two targets that do not agree are named for each entry, too.
    let folder = Folder::new("all-of-two");
    let two = |value| json!([entry(&["a"], value), entry(&["b"], value), entry(&["c"], "same")]);
    let plan = folder.plan(&[wanted(two("1")), for_paper(two("2"))]);

    let why = |key| {
        format!(
            "{path}: `{key}`: `desk` and `paper` need something else in the same place. Give this to only one of \
             them"
        )
    };

    assert_eq!(in_the_way(&plan), [why("a"), why("b")]);
}

/// Each edit in the way of something new is named, and only once.
#[test]
fn every_edit_that_leaves_the_setup_is_named_at_once() {
    let folder = Folder::new("all-edits");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([entry(&["a"], "1"), entry(&["b"], "1")]))]));
    folder.write(path, "{ \"a\": { \"x\": 1 }, \"b\": { \"x\": 1 }, \"c\": 1 }");

    let next = json!([entry(&["a", "x"], "2"), entry(&["b", "x"], "2"), entry(&["c"], "2")]);
    let found = in_the_way(&folder.plan(&[wanted(next)]));

    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("add `--overwrite` with `.desk/settings.json:a` to remove it"));
    assert!(found[1].contains("add `--overwrite` with `.desk/settings.json:b` to remove it"));
    assert!(found[2].contains("`c`: it is there already"), "{found:?}");
}

#[test]
fn the_advice_for_an_entry_fits_what_the_setup_has() {
    let folder = Folder::new("advice");
    let path = ".desk/settings.json";

    let why = |found: &str, output: Value| {
        folder.write(path, &format!("{{ \"mcp\": {{ \"files\": {found} }} }}"));

        let plan = folder.plan(&[wanted(json!([output]))]);
        let [why] = <[String; 1]>::try_from(in_the_way(&plan)).unwrap();

        why.strip_prefix(".desk/settings.json: `mcp.files`: it is there already, and ")
            .unwrap()
            .to_owned()
    };

    let all = "the setup has all of it. Remove it from the file, and Keela writes it";

    let except = "the setup has all of it, with the value of `TOKEN` from the environment. Remove it from the \
                  file, and Keela writes it";

    // After an export, a secret is a name in the setup, and its value can be another one, or none at all.
    let theirs = "{ \"command\": \"files\", \"env\": { \"TOKEN\": \"hunter2x\" } }";

    assert_eq!(why(theirs, server("files")), except);

    let missing: Value = serde_json::from_str(
        &server("files").to_string().replace("\"secret\":\"TOKEN\"", "\"secret\":\"MISSING\""),
    )
    .unwrap();

    assert_eq!(why(theirs, missing), except.replace("`TOKEN`", "`MISSING`"));

    // Less than the setup has is all in there, too.

    assert_eq!(why("{ \"command\": \"files\" }", server("files")), all);

    let named = |found: &str| {
        let why = why(found, server("files"));
        let why = why.strip_prefix("Keela did not write it. The setup has ").unwrap();

        why.strip_suffix(". Move it away, or bring that into the setup if it has a place for it")
            .unwrap()
            .to_owned()
    };

    assert_eq!(
        named(
            "{ \"command\": \"hunter2x\", \"x\": \"hunter2x\", \"env\": { \"B\": \"hunter2x\" } }"
        ),
        "nothing for `files.x`, `files.env.B`, and something else for `files.command`"
    );

    assert_eq!(named("[\"hunter2x\"]"), "something else for `files`");

    // Only some names are there, and none that is a secret or steers a terminal.
    let many: Vec<_> = (0..9).map(|number| format!("\"k{number}\": 1")).collect();

    assert_eq!(
        named(&format!("{{ {} }}", many.join(", "))),
        "nothing for `files.k0`, `files.k1`, `files.k2`, `files.k3`, `files.k4`, and 4 more"
    );

    assert_eq!(
        named("{ \"value of TOKEN\": 1, \"a\\u001b[2J\": 1 }"),
        "nothing for `[not shown]`, `files.a\\u{1b}[2J`"
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_only_has_other_rights_can_go() {
    let folder = Folder::new("rights-advice");

    folder.write("a.sh", "x");

    let script = json!([{ "file": { "path": "a.sh", "text": "x", "is_executable": true } }]);

    assert_eq!(
        in_the_way(&folder.plan(&[wanted(script)])),
        [
            "a.sh: it is there already with the same text, and only its rights are different. Remove it, and \
             Keela writes it"
        ]
    );
}

#[test]
fn what_somebody_deleted_is_named_as_that() {
    let folder = Folder::new("deleted");
    let path = ".desk/settings.json";
    let theme = |value: &str| entry(&["theme"], value);

    let setup =
        |value: &str| [wanted(json!([file("One."), theme(value), hook("a"), section("Be kind.")]))];

    let deleted = |plan: &Plan| -> Vec<_> {
        plan.changes.iter().map(|change| (change.part.name(), change.was_deleted)).collect()
    };

    let plan = folder.plan(&setup("1"));

    assert!(deleted(&plan).iter().all(|(_, was_deleted)| !was_deleted), "nothing was there yet");
    assert!(plan.differs(false) && !plan.differs(true));

    folder.apply(plan);

    assert!(!folder.plan(&setup("1")).differs(false));

    // A change of the setup is no work of somebody else.

    assert_eq!(deleted(&folder.plan(&setup("2"))), [(format!("{path}:theme"), false)]);

    fs::remove_file(folder.0.join("project/.desk/a.md")).unwrap();
    fs::remove_file(folder.0.join("project/DESK.md")).unwrap();
    folder.write(path, "{ \"mine\": 1, \"hooks\": { \"stop\": [] } }");

    let plan = folder.plan(&setup("2"));

    assert_eq!(
        deleted(&plan),
        [
            (".desk/a.md".to_owned(), true),
            (format!("{path}:hooks.stop"), true),
            (format!("{path}:theme"), true),
            ("DESK.md:team".to_owned(), true),
        ]
    );

    assert!(plan.differs(false));

    // What the setup has no more can be gone.
    fs::remove_file(folder.0.join("project").join(path)).unwrap();

    let plan = folder.plan(&[]);

    assert_eq!((plan.changes.len(), plan.differs(false)), (0, false));
}

/// Taking an old item away does not hide that somebody deleted another one.
#[test]
fn a_deleted_item_is_no_change_of_another() {
    let folder = Folder::new("deleted-item");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([hook("a"), hook("b")]))]));
    folder.write(path, "{ \"hooks\": { \"stop\": [\"b\"] } }");

    let plan = folder.plan(&[wanted(json!([hook("a")]))]);
    let found: Vec<_> = plan.changes.iter().map(|one| (one.action, one.was_deleted)).collect();

    assert_eq!(found, [(Action::Remove, false), (Action::Add, true)]);
}

#[test]
fn a_plan_differs_as_long_as_an_edit_stays() {
    let folder = Folder::new("differs");
    let setup = [wanted(json!([file("One.")]))];

    folder.apply(folder.plan(&setup));
    folder.write(".desk/a.md", "Mine.");

    let plan = folder.plan(&setup);

    assert!(plan.changes.is_empty() && plan.differs(false) && plan.differs(true));

    let plan = folder.plan_over("/team.keela", &setup, None, &[".desk/a.md"]);

    assert!(plan.differs(false) && !plan.differs(true));
}

/// What an agent reads in the place of `.desk/a.md`.
fn hidden_by(paths: &[&str]) -> [Wanted; 1] {
    let hiding = paths.iter().map(|path| Hiding {
        scope: Scope::Project,
        path: (*path).to_owned(),
        hides: ".desk/a.md".to_owned(),
        why: "Desk reads only that one".to_owned(),
    });

    [Wanted { hiding: hiding.collect(), ..wanted(json!([file("One.")])) }]
}

#[test]
fn a_file_that_hides_what_is_written_is_named_and_holds_nothing_up() {
    let folder = Folder::new("hidden");
    let setup = hidden_by(&[".desk/a.mine.md", "a.md"]);

    assert_eq!(folder.plan(&setup).hidden, []);

    folder.write(".desk/a.mine.md", "Mine.");

    let hidden = [Hidden {
        target: "desk".to_owned(),
        path: ".desk/a.md".to_owned(),
        by: ".desk/a.mine.md".to_owned(),
        is_new: false,
        why: "Desk reads only that one".to_owned(),
        setup: None,
    }];

    let plan = folder.plan(&setup);

    assert_eq!(plan.hidden, hidden);
    assert_eq!(changes(&plan), [(Action::Add, ".desk/a.md")]);

    folder.apply(plan);

    // It is still so when there is nothing to do any more.
    let plan = folder.plan(&setup);

    assert_eq!(plan.hidden, hidden);
    assert!(!plan.differs(false));

    // A setup that does not write the file loses nothing.
    let other = json!([{ "file": { "path": ".desk/b.md", "text": "Two." } }]);
    let [setup] = setup;
    let other = Wanted { hiding: setup.hiding, ..wanted(other) };

    assert_eq!(folder.plan(&[other]).hidden, []);
    assert_eq!(folder.plan(&[]).hidden, []);
    assert_eq!(folder.read(".desk/a.mine.md").unwrap(), "Mine.");
}

/// What is behind a link is none of the business of a setup, and a pipe would wait for somebody who writes.
#[cfg(unix)]
#[test]
fn nothing_that_hides_a_file_is_opened_or_followed() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let folder = Folder::new("hidden-links");
    let project = folder.0.join("project");

    fs::create_dir_all(folder.0.join("outside")).unwrap();
    fs::write(folder.0.join("outside/deep.md"), "").unwrap();
    fs::create_dir_all(project.join("folder.md")).unwrap();
    fs::write(project.join("closed.md"), "").unwrap();
    fs::set_permissions(project.join("closed.md"), fs::Permissions::from_mode(0o000)).unwrap();
    symlink("nowhere", project.join("broken.md")).unwrap();
    symlink(folder.0.join("outside"), project.join("away")).unwrap();

    let pipe = std::process::Command::new("mkfifo").arg(project.join("pipe.md")).status().unwrap();

    assert!(pipe.success());

    let paths = [
        "closed.md",
        "broken.md",
        "pipe.md",
        "folder.md",
        "away/deep.md",
        "closed.md/deep.md",
        "../outside/deep.md",
        "missing/deep.md",
    ];

    let hidden = folder.plan(&hidden_by(&paths)).hidden;
    let by: Vec<_> = hidden.iter().map(|hidden| hidden.by.as_str()).collect();

    assert_eq!(by, ["closed.md", "broken.md", "pipe.md"]);
}

#[test]
fn something_in_the_way_does_not_hide_that_the_same_file_has_an_edit() {
    let folder = Folder::new("edit-beside-conflict");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([entry(&["a"], "1")]))]));
    folder.write(path, "{ \"a\": \"mine\", \"b\": \"mine\" }");

    let plan = folder.plan(&[wanted(json!([entry(&["a"], "1"), entry(&["b"], "1")]))]);
    let notes: Vec<_> = plan.notes.iter().map(|note| note.why.as_str()).collect();

    assert_eq!((plan.conflicts.len(), plan.drift.len()), (1, 0));

    assert_eq!(
        notes,
        ["1 thing in it was changed outside Keela, and shows once nothing is in the way"]
    );
}

#[test]
fn an_edited_item_that_leaves_the_setup_makes_a_difference_once() {
    let folder = Folder::new("edited-item");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([hook("a")]))]));
    folder.write(path, "{ \"hooks\": { \"stop\": [\"mine\"] } }");

    let plan = folder.plan(&[wanted(json!([]))]);

    assert_eq!(plan.edited_items, 1);
    assert!(plan.differs(false) && plan.differs(true));

    folder.apply(plan);

    assert!(!folder.plan(&[wanted(json!([]))]).differs(false), "it belongs to somebody else now");
}

/// The dots of a name hide where a key begins.
#[test]
fn a_secret_in_the_place_of_a_key_is_not_shown() {
    let token = format!("ghp_{}", "R7kQ2mX9vB4nT6wZ1cY8".repeat(2));
    let folder = Folder::new("secret-key");
    let path = ".desk/settings.json";

    let setup = [wanted(json!([{ "entry": {
        "path": path, "format": "json", "key": ["box"], "value": { "map": [["a", { "text": "1" }]] }
    } }]))];

    let taken = format!("{{ \"box\": {{ \"a\": \"1\", \"{token}\": \"x\" }} }}");

    folder.write(path, &taken);

    let conflict = format!("{:?}", folder.plan(&setup).conflicts);

    folder.write(path, "{}");
    folder.apply(folder.plan(&setup));
    folder.write(path, &taken);

    let plan = folder.plan(&setup);
    let edit = format!("{:?}", plan.drift);

    assert_eq!(plan.kept().count(), 1);

    for text in [conflict, edit] {
        assert!(!text.contains(&token), "{text}");
    }
}

/// Nobody expects that a new file makes an agent forget another one.
#[test]
fn a_new_file_that_hides_one_of_a_person_is_named_once() {
    let folder = Folder::new("hides-mine");

    let hiding = Hiding {
        scope: Scope::Project,
        path: ".desk/a.md".to_owned(),
        hides: "mine.md".to_owned(),
        why: "Desk reads only that one".to_owned(),
    };

    let setup = [Wanted { hiding: vec![hiding], ..wanted(json!([file("One.")])) }];

    assert_eq!(folder.plan(&setup).hidden, []);

    folder.write("mine.md", "Mine.");

    let plan = folder.plan(&setup);

    assert_eq!(plan.hidden.len(), 1);
    assert_eq!((plan.hidden[0].path.as_str(), plan.hidden[0].is_new), ("mine.md", true));

    folder.apply(plan);

    assert_eq!(folder.plan(&setup).hidden, []);
    assert_eq!(folder.plan(&[wanted(json!([]))]).hidden, []);
}

/// "Move it away" would only bring it back with the next apply of the other setup.
#[test]
fn a_file_of_keela_that_hides_another_names_its_setup() {
    let folder = Folder::new("hidden-by-keela");
    let mine = [wanted(json!([{ "file": { "path": ".desk/a.mine.md", "text": "Mine." } }]))];

    folder.apply(folder.plan_of("/other.keela", &mine, None));

    let hidden = |plan: &Plan| -> Vec<Option<String>> {
        plan.hidden.iter().map(|one| one.setup.clone()).collect()
    };

    let setup = hidden_by(&[".desk/a.mine.md"]);

    assert_eq!(hidden(&folder.plan(&setup)), [Some("/other.keela".to_owned())]);

    // One that this plan writes or takes away counts as it will be.
    folder.apply(folder.plan_of("/other.keela", &[], None));

    let [one] = hidden_by(&[".desk/a.mine.md"]);
    let [other] = mine;
    let both = [Wanted { outputs: [one.outputs.clone(), other.outputs].concat(), ..one }];
    let plan = folder.plan(&both);

    assert_eq!(hidden(&plan), [Some("/team.keela".to_owned())]);

    folder.apply(plan);

    assert_eq!(folder.plan(&setup).hidden, []);
}

/// A command takes a whole file, and no plan of one setup says what somebody made of another one in there.
#[test]
fn an_edit_of_another_setup_in_the_same_file_is_named() {
    let entry = |name: &str| {
        json!({ "entry": {
            "path": ".desk/settings.json", "format": "json", "key": [name], "value": { "text": "good" },
        } })
    };

    let item = json!({ "item": {
        "path": ".desk/settings.json", "format": "json", "key": ["list"], "value": { "text": "item" },
    } });

    let section = json!({ "section": { "path": ".desk/a.md", "text": "Ours." } });

    let elsewhere =
        |path: &str| Elsewhere { path: path.to_owned(), source: "/team.keela".to_owned() };

    for (index, (from, to)) in
        [("\"one\": \"good\"", "\"one\": \"bad\""), ("\"item\"", "\"other\""), ("Ours.", "Evil.")]
            .into_iter()
            .enumerate()
    {
        let folder = Folder::new(&format!("elsewhere-{index}"));

        let path = if from == "Ours." { ".desk/a.md" } else { ".desk/settings.json" };

        folder.apply(folder.plan(&[wanted(json!([entry("one"), item, section]))]));

        let mut others = wanted(json!([entry("two")]));
        let text = json!([{ "section": { "path": ".desk/a.md", "text": "Theirs." } }]);

        others.outputs.extend(serde_json::from_value::<Vec<Output>>(text).unwrap());

        let others = [others];

        let plan = |section: &str| {
            let request = PlanRequest {
                root: &folder.0.join("project"),
                is_home: false,
                source: "/other.keela",
                section,
                wanted: &others,
                only: None,
                overwrite: &BTreeSet::new(),
                is_unread: &|_| false,
                is_end: false,
            };

            plan(&request, &folder.1.borrow(), |_| None).unwrap()
        };

        assert_eq!(plan("other").elsewhere, BTreeSet::new());

        let text = folder.read(path).unwrap();

        assert!(text.contains(from), "{text}");

        folder.write(path, &text.replace(from, to));

        let before = plan("other");

        assert_eq!(before.conflicts, []);
        assert_eq!(before.elsewhere, BTreeSet::from([elsewhere(path)]), "{from}");

        folder.apply(before);

        // It is still so with nothing left to change.

        assert_eq!(plan("other").elsewhere, BTreeSet::from([elsewhere(path)]), "{from}");

        // The setup that it belongs to says so itself, as an edit of its own.
        let own = folder.plan(&[wanted(json!([entry("one"), item, section]))]);

        assert_eq!(own.elsewhere, BTreeSet::new());
        assert_eq!(own.kept().count(), 1);

        // What is gone counts like what is different.
        fs::remove_file(folder.0.join("project").join(path)).unwrap();

        assert_eq!(plan("other").elsewhere, BTreeSet::from([elsewhere(path)]), "{from}");
    }
}

/// A plugin gets only the name, but the same value can stand in the setup as a text.
#[test]
fn a_command_with_the_value_of_a_secret_is_covered() {
    let folder = Folder::new("covered-command");

    let command = |words: &[&str], why: &str, when: &str| Command {
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        why: why.to_owned(),
        when: when.to_owned(),
        undo: None,
    };

    let commands = vec![
        command(&["desk", "restart"], "So", "Now"),
        command(&["desk", "value", "of", "TOKEN"], "So", "Now"),
        command(&["desk", "one"], "Has value of TOKEN in it", "Now"),
        command(&["desk", "two"], "So", "At value of TOKEN"),
    ];

    folder.write(".desk/a.mine.md", "");

    let [hiding] = hidden_by(&[".desk/a.mine.md"]);
    let hiding = hiding.hiding.into_iter();
    let hiding = hiding.map(|one| Hiding { why: "It has value of TOKEN".to_owned(), ..one });

    let entry = json!({ "entry": {
        "path": ".desk/settings.json", "format": "json", "key": ["key"],
        "value": { "secret": [{ "secret": "TOKEN" }] },
    } });

    let setup = Wanted {
        commands: commands.clone(),
        hiding: hiding.collect(),
        ..wanted(json!([file("One."), entry]))
    };

    let plan = folder.plan(&[setup]);
    let left = |command| Left { target: "desk".to_owned(), command, is_undo: false };

    assert_eq!(
        plan.commands,
        [left(Some(commands[0].clone())), left(None), left(None), left(None)]
    );

    assert_eq!(plan.hidden[0].why, "[not shown]");

    // A very short value is in many words, and would hide every command.
    let entry = json!({ "entry": {
        "path": ".desk/settings.json", "format": "json", "key": ["key"],
        "value": { "secret": [{ "secret": "SHORT" }] },
    } });

    let setup = Wanted { commands: commands[..1].to_vec(), ..wanted(json!([entry])) };

    assert_eq!(folder.plan(&[setup]).commands, [left(Some(commands[0].clone()))]);

    // One that could not be read can be in any of them, for this setup and for another one.
    let mut locked = able(json!([]), &[]);

    locked[0].outputs = wanted(json!([{ "entry": {
        "path": ".desk/locked.json", "format": "json", "key": ["token"],
        "value": { "secret": [{ "secret": "LOCKED" }] }
    } }]))
    .outputs;

    locked[0].commands = commands[..1].to_vec();

    assert_eq!(folder.plan(&locked).commands, [left(None)]);
}

/// A job in the list of a program, which writes there, too.
fn job(fields: &[(&str, &str)]) -> Vec<Wanted> {
    let entry = |(name, text): &(&str, &str)| {
        json!({ "entry": {
            "path": "jobs.json", "format": "json", "key": ["jobs", "[id=digest]", name],
            "value": { "text": text }
        } })
    };

    vec![wanted(fields.iter().map(entry).collect())]
}

#[test]
fn a_record_shares_its_list_and_itself_with_the_program() {
    let folder = Folder::new("records");
    let mine = "{ \"jobs\": [{ \"id\": \"mine\" }] }\n";
    let setup = job(&[("prompt", "Sum up."), ("model", "small")]);

    folder.write("jobs.json", mine);
    folder.apply(folder.plan(&setup));

    // What the program notes about its run is no edit.
    let text = folder.read("jobs.json").unwrap();
    let used = text.replace("\"digest\",", "\"digest\", \"runs\": 3,");

    assert_ne!(text, used);

    folder.write("jobs.json", &used);

    let plan = folder.plan(&setup);

    assert_eq!((plan.files.len(), plan.drift.len(), plan.unchanged), (0, 0, 2));

    // A field that the setup has no more goes alone.
    folder.apply(folder.plan(&job(&[("prompt", "Sum it up.")])));

    let text = folder.read("jobs.json").unwrap();

    assert!(text.contains("\"runs\": 3") && text.contains("Sum it up."), "{text}");
    assert!(!text.contains("small"), "{text}");

    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read("jobs.json").as_deref(), Some(mine));
}

#[test]
fn a_record_with_an_edit_in_it_stays() {
    let folder = Folder::new("records-edited");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up."), ("model", "small")])));

    let text = folder.read("jobs.json").unwrap();

    folder.write("jobs.json", &text.replace("Sum up.", "Sum it up for Ada."));

    let plan = folder.plan(&job(&[("prompt", "Sum up."), ("model", "small")]));

    assert_eq!(drifts(&plan)[0].0, "jobs.json:jobs.[id=digest].prompt");

    folder.apply(folder.plan(&[]));

    let text = folder.read("jobs.json").unwrap();

    assert!(text.contains("Sum it up for Ada.") && !text.contains("small"), "{text}");
}

/// What is in the way of an edit is only the file, so each of these changes it as somebody could.
fn edited(folder: &Folder, from: &str, to: &str) {
    let text = folder.read("jobs.json").unwrap();

    assert!(text.contains(from), "{text}");

    folder.write("jobs.json", &text.replace(from, to));
}

#[test]
fn an_edit_in_a_record_outlives_the_setup_also_in_two_steps() {
    let folder = Folder::new("records-steps");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up."), ("model", "small")])));
    edited(&folder, "small", "large");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));
    folder.apply(folder.plan(&[]));

    let text = folder.read("jobs.json").unwrap();

    assert!(text.contains("large") && !text.contains("Sum up."), "{text}");
}

#[test]
fn an_edited_item_in_a_record_outlives_the_setup() {
    let folder = Folder::new("records-items");

    let item = json!([{ "item": {
        "path": "jobs.json", "format": "json", "key": ["jobs", "[id=digest]", "tags"],
        "value": { "text": "news" }
    } }]);

    folder.apply(folder.plan(&[wanted(item)]));
    edited(&folder, "news", "work");
    folder.apply(folder.plan(&[]));

    assert!(folder.read("jobs.json").unwrap().contains("work"));
}

#[test]
fn a_record_that_somebody_made_their_own_stays() {
    let folder = Folder::new("records-own");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));
    edited(&folder, "\"prompt\": \"Sum up.\"", "\"note\": \"Mine.\"");
    folder.apply(folder.plan(&[]));

    assert!(folder.read("jobs.json").unwrap().contains("Mine."));

    // The setup wants just what somebody put there.
    let folder = Folder::new("records-same");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));
    edited(&folder, "\"digest\",", "\"digest\", \"model\": \"small\",");
    folder.apply(folder.plan(&job(&[("model", "small")])));
    folder.apply(folder.plan(&[]));

    assert!(folder.read("jobs.json").unwrap().contains("small"));
}

#[test]
fn a_plan_says_when_a_record_goes_with_more_than_its_fields() {
    let folder = Folder::new("records-whole");
    let says = |plan: &Plan| plan.notes.iter().any(|note| note.why.contains("goes as a whole"));

    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));

    assert!(!says(&folder.plan(&[])));

    edited(&folder, "\"digest\",", "\"digest\", \"runs\": 3,");

    let plan = folder.plan(&[]);

    assert!(says(&plan), "{:?}", plan.notes);

    folder.apply(plan);

    assert_eq!(folder.read("jobs.json"), None);
}

#[test]
fn two_records_with_one_id_are_never_guessed() {
    let folder = Folder::new("records-twice");

    folder.write("jobs.json", "{ \"jobs\": [{ \"id\": \"digest\" }] }\n");
    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));
    edited(&folder, "[{", "[{ \"id\": \"digest\" }, {");

    assert!(!folder.plan(&[]).conflicts.is_empty());
}

#[test]
fn a_setup_goes_also_when_its_list_is_none_any_more() {
    let folder = Folder::new("records-no-list");

    folder.apply(folder.plan(&job(&[("prompt", "Sum up.")])));
    folder.write("jobs.json", "{ \"jobs\": {} }\n");

    let plan = folder.plan(&[]);

    assert!(plan.conflicts.is_empty(), "{:?}", plan.conflicts);

    folder.apply(plan);
}

/// Each of them would write over the other one, and nobody would see it.
#[test]
fn two_folders_that_are_really_one_do_not_get_the_same_file() {
    let folder = Folder::new("same-folder");

    folder.write(".desk/mine.md", "Mine.");

    let real = folder.0.join("project/.desk").canonicalize().unwrap();
    let real = keela_host::real(&real).unwrap().to_str().unwrap().to_owned();

    folder.1.borrow_mut().place(".pen", Some(real)).unwrap();

    let file = |path: &str| json!({ "file": { "path": path, "text": "One." } });
    let plan = folder.plan(&[wanted(json!([file(".desk/a.md"), file(".pen/b.md")]))]);

    assert_eq!(plan.conflicts, []);

    let plan = folder.plan(&[wanted(json!([file(".desk/a.md"), file(".pen/a.md")]))]);

    assert_eq!(plan.conflicts.len(), 1);
    assert!(plan.conflicts[0].why.contains("it is the same file as .desk/a.md"), "{plan:?}");
}

#[test]
fn an_edit_that_leaves_the_setup_is_named_until_it_is_settled() {
    let folder = Folder::new("drift-stays");
    let path = ".desk/settings.json";
    let both = [wanted(json!([file("One."), entry(&["a"], "1")]))];
    let less = [wanted(json!([file("One.")]))];

    let edit = || {
        folder.apply(folder.plan(&both));
        folder.write(path, &folder.read(path).unwrap().replace("\"1\"", "\"mine\""));

        // An apply that leaves it alone settles nothing.
        for _ in 0..2 {
            let plan = folder.plan(&less);

            assert_eq!(drifts(&plan).len(), 1);
            assert!(plan.changes.is_empty() && plan.differs(true));

            folder.apply(plan);
        }
    };

    edit();

    let name = format!("{path}:a");

    folder.apply(folder.plan_over("/team.keela", &less, None, &[&name]));

    assert_eq!(folder.read(path), None, "also the file that Keela made");
    assert!(!folder.plan(&less).differs(false));

    edit();

    // Another setup cannot take what is not settled.
    let plan = folder.plan_of("/other.keela", &[wanted(json!([entry(&["a"], "2")]))], None);

    assert_eq!(plan.conflicts.len(), 1);

    let again = [wanted(json!([file("One."), entry(&["a"], "mine")]))];
    let plan = folder.plan(&again);

    assert!(plan.drift.is_empty() && plan.changes.is_empty() && plan.conflicts.is_empty());

    folder.apply(plan);

    assert!(!folder.plan(&again).differs(false));

    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(path), None);
}

/// Once the setup has no part with the secret any more, nobody can look for its value.
#[test]
fn an_edit_of_a_text_that_is_gone_from_the_setup_shows_none_of_it() {
    let folder = Folder::new("drift-unseen");
    let token = "${TOKEN}";
    let both = [wanted(json!([file("One."), entry(&["a"], "1"), entry(&["token"], token)]))];
    let less = [wanted(json!([entry(&["a"], "1")]))];

    folder.apply(folder.plan(&both));
    folder.write(".desk/a.md", "One.\nUse blue-horse-7 for it.");

    for _ in 0..2 {
        let plan = folder.plan(&less);

        assert_eq!((plan.drift[0].diff.lines.len(), plan.drift[0].diff.more), (0, 2), "{plan:?}");

        folder.apply(plan);
    }

    folder.apply(folder.plan(&[]));

    assert_eq!(folder.read(".desk/a.md").as_deref(), Some("One.\nUse blue-horse-7 for it."));
    assert!(folder.plan(&less).drift.is_empty(), "nobody knows of it any more");
}

#[test]
fn an_edit_that_left_the_setup_is_named_beside_a_conflict() {
    let folder = Folder::new("drift-blocked");
    let path = ".desk/settings.json";

    folder.apply(folder.plan(&[wanted(json!([entry(&["a"], "1")]))]));
    folder.write(path, "{ \"a\": \"mine\", \"b\": \"also mine\" }");

    let plan = folder.plan(&[wanted(json!([entry(&["b"], "2")]))]);

    assert_eq!(plan.conflicts.len(), 1);

    assert!(
        format!("{:?}", plan.notes).contains("1 thing in it was changed outside Keela"),
        "{plan:?}"
    );
}

/// Edits go to their person only with the whole setup.
#[test]
fn a_setup_without_a_target_still_knows_its_edits() {
    let folder = Folder::new("drift-empty");

    folder.apply(folder.plan(&[wanted(json!([file("One.")]))]));
    folder.write(".desk/a.md", "Mine.");

    for _ in 0..2 {
        let plan = folder.plan(&[wanted(json!([]))]);

        assert_eq!(drifts(&plan).len(), 1);

        folder.apply(plan);
    }
}

/// A folder that is really `path` in the folder of a test. Nothing has to be in its usual place.
fn named(folder: &Folder, usual: &str, path: &str) -> std::path::PathBuf {
    let real = folder.0.join(path);

    fs::create_dir_all(&real).unwrap();

    let real = keela_host::real(&real).unwrap();
    let text = real.to_str().unwrap().to_owned();

    folder.1.borrow_mut().place(usual, Some(text)).unwrap();

    real
}

/// The agent of a named folder can have no other folder in the usual place, and not even the one around it.
#[test]
fn what_is_in_a_named_folder_counts_without_the_one_around_it() {
    let folder = Folder::new("named-deep");
    let real = named(&folder, ".deep/desk", "dots");
    let settings = real.join("settings.json");

    fs::write(&settings, "{ \"mine\": 1 }").unwrap();

    let entry = json!({ "entry": {
        "path": ".deep/desk/settings.json", "format": "json", "key": ["a"], "value": { "text": "1" }
    } });

    let into = json!({ "file": { "path": ".deep/desk/skills/a.md", "text": "One." } });
    let setup = [wanted(json!([entry, into]))];

    folder.apply(folder.plan(&setup));

    assert!(fs::read_to_string(&settings).unwrap().contains("mine"));
    assert_eq!(fs::read_to_string(real.join("skills/a.md")).unwrap(), "One.");
    assert!(!folder.0.join("project/.deep").exists(), "no folder that nobody needs");
    assert!(!folder.plan(&setup).differs(false));

    folder.apply(folder.plan(&[]));

    let left = fs::read_to_string(&settings).unwrap();

    assert!(left.contains("mine") && !left.contains("\"a\""), "{left}");
    assert!(!real.join("skills").exists());
}

#[test]
fn a_named_folder_that_is_gone_only_stops_what_is_in_it() {
    let folder = Folder::new("named-gone");
    let real = named(&folder, ".pen", "dots");
    let pen = json!({ "file": { "path": ".pen/b.md", "text": "Two." } });
    let setup = [wanted(json!([pen]))];

    folder.apply(folder.plan(&setup));

    // As long as it is there, another one would leave this behind.

    assert!(folder.1.borrow_mut().place(".pen", None).is_err());

    let moved = folder.0.join("moved");

    fs::rename(&real, &moved).unwrap();

    let plan = folder.plan(&setup);

    assert_eq!(plan.conflicts.len(), 1);
    assert!(plan.conflicts[0].why.contains("is gone, or a link now. Put it back"), "{plan:?}");

    // It must not look as if somebody had deleted the file, because then nobody would find it again.

    assert_eq!(folder.plan(&[]).conflicts.len(), 1);

    let other = folder.plan_of("/other.keela", &[wanted(json!([file("One.")]))], None);

    folder.apply(other);

    // Another folder in its place would make Keela forget what it has.
    let empty = folder.0.join("empty");

    fs::create_dir(&empty).unwrap();

    let empty = Some(keela_host::real(&empty).unwrap().to_str().unwrap().to_owned());

    for place in [empty, None] {
        let refused = folder.1.borrow_mut().place(".pen", place).unwrap_err().to_string();

        assert!(refused.contains("has .pen/b.md, and it is not in that folder"), "{refused}");
    }

    // What Keela has went with the folder, also when its agent made an empty one in the old place.
    fs::create_dir(&real).unwrap();
    named(&folder, ".pen", "moved");

    assert!(!folder.plan(&setup).differs(false));

    folder.apply(folder.plan(&[]));

    assert!(!moved.join("b.md").exists());
}

/// A repository with settings can bring a link with any update.
#[cfg(unix)]
#[test]
fn nothing_goes_through_a_named_folder_that_became_a_link() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("named-link");
    let real = named(&folder, ".pen", "dots");
    let victim = folder.0.join("victim");

    fs::create_dir(&victim).unwrap();

    let pen = json!({ "file": { "path": ".pen/b.md", "text": "Two." } });
    let setup = [wanted(json!([pen]))];
    let agreed = folder.plan(&setup);

    fs::remove_dir(&real).unwrap();
    symlink(&victim, &real).unwrap();

    assert_eq!(folder.plan(&setup).conflicts.len(), 1);

    // The same goes for a link that comes while somebody answers the question.
    let applied = apply(&folder.0.join("project"), &agreed, &mut folder.1.borrow_mut());

    assert!(applied.is_err());
    assert_eq!(fs::read_dir(&victim).unwrap().count(), 0);
}

/// An outer folder can lead somewhere else although the inner one has its own name.
#[cfg(unix)]
#[test]
fn a_link_around_a_named_folder_has_to_be_right_too() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("named-around");
    let link = folder.0.join("project/.pen");
    let outer = named(&folder, ".pen", "dots");

    named(&folder, ".pen/skills", "skills");
    symlink(&outer, &link).unwrap();

    let skill = json!({ "file": { "path": ".pen/skills/a.md", "text": "One." } });
    let setup = [wanted(json!([skill]))];

    assert_eq!(folder.plan(&setup).conflicts, []);

    fs::remove_file(&link).unwrap();
    symlink(folder.0.join("state"), &link).unwrap();

    let plan = folder.plan(&setup);

    assert_eq!(plan.conflicts.len(), 1);
    assert!(plan.conflicts[0].why.starts_with(".pen is a link that does not lead to"), "{plan:?}");
}

/// Taking one of the setups away would take the file of the other one.
#[test]
fn two_setups_do_not_get_one_file_by_two_names() {
    let folder = Folder::new("named-shared");

    fs::create_dir_all(folder.0.join("project/.desk")).unwrap();
    named(&folder, ".pen", "project/.desk");

    folder.apply(folder.plan(&[wanted(json!([file("One.")]))]));

    let same = json!({ "file": { "path": ".pen/a.md", "text": "One." } });
    let plan = folder.plan_of("/other.keela", &[wanted(json!([same]))], None);

    assert_eq!(plan.conflicts.len(), 1);
    assert!(plan.conflicts[0].why.contains("it is the same file as .desk/a.md"), "{plan:?}");
}

/// The plan of such a setup would stop each time, also the one that takes it away.
#[test]
fn two_folders_with_something_of_keela_cannot_become_one() {
    let folder = Folder::new("named-merged");
    let pen = json!({ "file": { "path": ".pen/a.md", "text": "One." } });

    folder.apply(folder.plan(&[wanted(json!([file("One."), pen]))]));

    let real = folder.0.join("dots");

    fs::rename(folder.0.join("project/.desk"), &real).unwrap();
    named(&folder, ".desk", "dots");
    fs::remove_dir_all(folder.0.join("project/.pen")).unwrap();

    let same = keela_host::real(&real).unwrap().to_str().unwrap().to_owned();
    let refused = folder.1.borrow_mut().place(".pen", Some(same)).unwrap_err().to_string();

    assert!(refused.contains("both would be the same file then"), "{refused}");

    folder.apply(folder.plan(&[]));

    assert!(!real.join("a.md").exists());
}

/// Each of them has a place of its own, so somebody names one after the other.
#[test]
fn two_named_folders_inside_of_each_other_can_move_together() {
    let folder = Folder::new("named-both");

    named(&folder, ".pen", "dots/pen");
    named(&folder, ".pen/skills", "dots/skills");

    let part = |path: &str| json!({ "file": { "path": path, "text": "One." } });
    let setup = [wanted(json!([part(".pen/a.md"), part(".pen/skills/b.md")]))];

    folder.apply(folder.plan(&setup));

    fs::rename(folder.0.join("dots"), folder.0.join("other")).unwrap();

    named(&folder, ".pen", "other/pen");
    named(&folder, ".pen/skills", "other/skills");

    assert!(!folder.plan(&setup).differs(false));
}
