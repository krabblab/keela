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

    assert!(plan.conflicts[0].why.starts_with("the setup /team.keela has it for `paper`"));
}

#[test]
fn a_name_that_cannot_be_used_stops_the_plan() {
    let folder = Folder::new("names");
    let root = folder.0.join("project");
    let setup = [wanted(json!([section("Be kind.")]))];

    let request = PlanRequest {
        root: &root,
        source: "/con.keela",
        section: "con",
        wanted: &setup,
        only: None,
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

        if !is_edited {
            assert_eq!(folder.read(path).as_deref(), is_there.then_some(mine), "{seed}");
            assert_eq!(folder.read("DESK.md").as_deref(), is_there.then_some("# Mine\n"));
        }
    }
}
