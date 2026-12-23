//! A plan says everything that will change, and touches nothing of somebody else.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use keela_host::{Action, Ownership, Plan, PlanRequest, Wanted, plan};
use keela_target::{Ability, AbilityKind, Output};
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
        let root = self.0.join("project");
        let request = PlanRequest { root: &root, source, section: "team", wanted, only };

        let value_of = |name: &str| (name != "MISSING").then(|| format!("value of {name}"));

        plan(&request, &self.1.borrow(), value_of).unwrap()
    }

    /// Does what a plan says, and nothing else.
    fn apply(&self, plan: Plan) {
        assert_eq!(plan.conflicts, []);

        for file in &plan.files {
            assert_eq!(self.read(&file.path), file.before);

            match &file.after {
                Some(text) => self.write(&file.path, text),
                None => fs::remove_file(self.0.join("project").join(&file.path)).unwrap(),
            }
        }

        self.1.borrow_mut().remember(plan.owned, plan.made, plan.able).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wanted(outputs: Value) -> Wanted {
    let outputs: Vec<Output> = serde_json::from_value(outputs).unwrap();

    Wanted { target: "desk".to_owned(), outputs, abilities: Vec::new() }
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

    // Neither does what somebody changed later.
    fs::remove_file(folder.0.join("project/.desk/a.md")).unwrap();
    folder.apply(folder.plan(&setup));

    folder.write(".desk/a.md", "One, and more.");
    folder.write("DESK.md", &folder.read("DESK.md").unwrap().replace("kind", "rude"));

    let plan = folder.plan(&setup);

    assert_eq!(plan.conflicts.len(), 2, "{}", why(&plan));
    assert!(why(&plan).contains("it was changed since Keela wrote it"));

    let plan = folder.plan(&[]);

    assert_eq!((why(&plan).as_str(), plan.notes.len()), ("", 2));

    folder.apply(plan);

    assert_eq!(folder.read(".desk/a.md").unwrap(), "One, and more.");
    assert!(folder.read("DESK.md").unwrap().contains("Be rude."));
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
        assert!(plan.conflicts[0].why.starts_with("the setup /team.keela has it for `desk`"));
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
