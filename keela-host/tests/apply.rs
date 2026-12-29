//! An apply does all of a plan or nothing, and leaves no copy of a secret behind.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use keela_host::{
    ApplyError, Ownership, Plan, PlanRequest, Recovered, Wanted, apply, checksum, plan, recover,
};

use keela_target::{Ability, AbilityKind, Command, Lock};
use serde_json::{Value, json};

struct Folder {
    folder: PathBuf,
    ownership: Ownership,
    locks: Vec<Lock>,
    commands: Vec<Command>,
    abilities: Vec<Ability>,
    /// The value of each secret here.
    value: Option<&'static str>,
    /// Whether a password manager has it, and does not answer.
    is_locked: bool,
    source: &'static str,
    /// The secrets that the setup has, also when a file only names them.
    secrets: BTreeSet<String>,
}

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-apply-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("project")).unwrap();

        let ownership = Ownership::open_in(&folder.join("state"), &folder.join("project"));

        Self {
            folder,
            ownership: ownership.unwrap(),
            locks: Vec::new(),
            commands: Vec::new(),
            abilities: Vec::new(),
            value: Some("s3cret"),
            is_locked: false,
            source: "/team.keela",
            secrets: BTreeSet::new(),
        }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.folder.join("project").join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path(path);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.path(path)).ok()
    }

    fn plan(&self, outputs: Value) -> Plan {
        self.plan_for(&["desk"], outputs)
    }

    /// Without a target, the setup is gone, and so could its plugin be.
    fn plan_for(&self, targets: &[&str], outputs: Value) -> Plan {
        let root = self.path("");

        let wanted = |target: &&str| Wanted {
            target: (*target).to_owned(),
            outputs: serde_json::from_value(outputs.clone()).unwrap(),
            abilities: self.abilities.clone(),
            hiding: Vec::new(),
            locks: self.locks.clone(),
            commands: self.commands.clone(),
            secrets: self.secrets.clone(),
        };

        let request = PlanRequest {
            root: &root,
            is_home: false,
            source: self.source,
            section: "team",
            wanted: &targets.iter().map(wanted).collect::<Vec<_>>(),
            only: None,
            overwrite: &BTreeSet::new(),
            is_unread: &|_| self.is_locked,
            is_end: false,
        };

        plan(&request, &self.ownership, |_| self.value.map(str::to_owned)).unwrap()
    }

    /// The names of the secrets that the record has.
    fn remembered(&self) -> BTreeSet<String> {
        self.ownership.beside().secrets.into_iter().map(|secret| secret.name).collect()
    }

    fn apply(&mut self, plan: Plan) -> Result<(), ApplyError> {
        apply(&self.folder.join("project"), &plan, &mut self.ownership)
    }

    fn recover(&mut self) -> Result<Option<Recovered>, ApplyError> {
        recover(&self.folder.join("project"), &mut self.ownership)
    }

    /// The record of this folder, which does not have to be there yet.
    fn record(&self) -> PathBuf {
        let state = fs::read_dir(self.folder.join("state")).unwrap();
        let mut files = state.map(|entry| entry.unwrap().path());

        let lock = files.find(|path| path.file_stem().is_some_and(|name| name.len() == 64));

        lock.unwrap().with_extension("json")
    }

    /// The checksum by which a copy knows its record.
    fn printed(&self) -> String {
        checksum(&fs::read(self.record()).unwrap())
    }

    /// The copies of files that are still there.
    fn copies(&self) -> Vec<PathBuf> {
        let state = fs::read_dir(self.folder.join("state")).unwrap();
        let state = state.map(|entry| entry.unwrap().path());

        state.filter(|path| path.extension().is_some_and(|end| end == "copy")).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn file(path: &str, text: &str) -> Value {
    json!({ "file": { "path": path, "text": text } })
}

fn token(path: &str) -> Value {
    json!({ "entry": {
        "path": path, "format": "json", "key": ["token"], "value": { "secret": [{ "secret": "TOKEN" }] }
    } })
}

#[test]
fn a_file_that_changed_after_the_plan_stops_everything() {
    let mut folder = Folder::new("late");

    folder.write("b.json", "{}");

    let plan = folder.plan(json!([file("a/a.md", "One."), token("b.json")]));

    folder.write("b.json", "{ \"mine\": 1 }");

    let error = folder.apply(plan).unwrap_err();

    assert!(matches!(&error, ApplyError::Changed(path) if path == "b.json"), "{error}");
    assert!(!folder.path("a").exists());
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);
    assert_eq!(folder.ownership.owned(), []);
}

#[test]
fn a_plan_with_something_in_the_way_is_never_done() {
    let mut folder = Folder::new("blocked");

    folder.write("a.md", "Mine.");

    let plan = folder.plan(json!([file("a.md", "One."), file("b.md", "Two.")]));

    assert!(matches!(folder.apply(plan), Err(ApplyError::Blocked)));
    assert_eq!(folder.read("b.md"), None);
}

#[cfg(unix)]
#[test]
fn a_failure_in_the_middle_puts_everything_back() {
    use std::os::unix::fs::PermissionsExt;

    let mut folder = Folder::new("fails");

    let set = |path: PathBuf, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };

    let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;

    folder.write("a.json", "{}");
    folder.write("z/mine.md", "Mine.");
    set(folder.path("a.json"), 0o640);

    let outputs = json!([token("a.json"), file("b/c/new.md", "New."), file("z/last.md", "Last.")]);
    let plan = folder.plan(outputs.clone());

    // The last file cannot be written, when the others are there already.
    set(folder.path("z"), 0o500);

    let error = folder.apply(plan).unwrap_err();

    set(folder.path("z"), 0o700);

    assert!(matches!(&error, ApplyError::Failed { path, .. } if path == "z/last.md"), "{error}");
    assert!(error.to_string().ends_with("Everything is as it was before"), "{error}");
    assert_eq!(folder.read("a.json").unwrap(), "{}");
    assert_eq!(mode(folder.path("a.json")), 0o640);
    assert!(!folder.path("b").exists());
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);
    assert_eq!(folder.ownership.owned(), []);

    // The same without the obstacle.
    let plan = folder.plan(outputs);

    folder.apply(plan).unwrap();

    assert!(folder.read("a.json").unwrap().contains("s3cret"));
    assert_eq!(mode(folder.path("a.json")), 0o640, "a file keeps its rights");
    assert_eq!(folder.copies(), [] as [PathBuf; 0], "a copy could have the secret");

    let plan = folder.plan(json!([token("new.json")]));

    folder.apply(plan).unwrap();

    assert_eq!(mode(folder.path("new.json")), 0o600, "a new file with a secret is closed");
    assert!(!folder.path("b").exists(), "a folder that Keela made goes with its last file");
    assert_eq!(folder.read("z/mine.md").unwrap(), "Mine.");

    // People put their keys there, too.
    let level = json!({ "text": "low" });

    let level =
        json!({ "entry": { "path": ".env", "format": "env", "key": ["LEVEL"], "value": level } });

    let plan = folder.plan(json!([level]));

    folder.apply(plan).unwrap();

    assert_eq!(mode(folder.path(".env")), 0o600, "a new file with variables is closed");
}

/// Makes the copy that a Keela leaves behind when its machine stops in the middle.
fn interrupt(folder: &Folder, after: &str, files: &Value) {
    let copy = json!({ "after": after, "files": files, "folders": ["d"], "unneeded": ["old"] });

    fs::write(folder.record().with_extension("copy"), copy.to_string()).unwrap();
}

fn kept(path: &str, before: Option<&str>, after: Option<&str>) -> Value {
    let state = |text: Option<&str>| json!({ "text": text, "mode": null });

    json!({ "path": path, "before": state(before), "after": state(after) })
}

const NO_RECORD: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[test]
fn an_interrupted_apply_is_found_and_undone() {
    let mut folder = Folder::new("crash");

    assert_eq!(folder.recover().unwrap(), None);

    let files = json!([
        kept("a.md", Some("Old."), Some("New.")),
        kept("b.md", Some("Old."), None),
        kept("c.md", Some("Old."), Some("New.")),
        kept("d/e.md", None, Some("New.")),
    ]);

    // The first two and the last one were done, and another one was being written.
    folder.write("a.md", "New.");
    folder.write("c.md", "Old.");
    folder.write("c.md.keela-part", "s3cret");
    folder.write("d/e.md", "New.");
    folder.write("d/e.md.keela-part", "s3cret");
    interrupt(&folder, NO_RECORD, &files);

    assert!(folder.ownership.is_interrupted());

    let plan = folder.plan(json!([file("f.md", "One.")]));

    assert!(matches!(folder.apply(plan), Err(ApplyError::Interrupted)));

    let Some(Recovered::Restored(paths)) = folder.recover().unwrap() else { panic!() };

    assert_eq!(paths, ["a.md", "b.md", "c.md", "d/e.md"]);

    for path in ["a.md", "b.md", "c.md"] {
        assert_eq!(folder.read(path).unwrap(), "Old.");
    }

    assert_eq!(folder.read("c.md.keela-part"), None, "it can have a secret");
    assert!(!folder.path("d").exists());
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);

    // What somebody wrote since then stays, and so does the copy.
    folder.write("a.md", "Newer.");
    interrupt(&folder, NO_RECORD, &files);

    let error = folder.recover().unwrap_err().to_string();

    assert!(error.contains("could not be put back: a.md"), "{error}");
    assert_eq!(folder.read("a.md").unwrap(), "Newer.");
    assert_eq!(folder.copies().len(), 1);

    // A copy is only a file, and can lead nowhere else.
    interrupt(&folder, NO_RECORD, &json!([kept("../a", Some("x"), None)]));

    assert!(folder.recover().unwrap_err().to_string().contains("damaged"));
    assert!(!folder.folder.join("a").exists());
}

#[cfg(unix)]
#[test]
fn rights_that_somebody_chose_since_then_stay() {
    use std::os::unix::fs::PermissionsExt;

    let mut folder = Folder::new("rights");
    let state = |text: &str| json!({ "text": text, "mode": 0o644 });

    folder.write("a.json", "Old.");
    fs::set_permissions(folder.path("a.json"), fs::Permissions::from_mode(0o600)).unwrap();

    let file = json!({ "path": "a.json", "before": state("Old."), "after": state("New.") });

    interrupt(&folder, NO_RECORD, &json!([file]));

    assert!(matches!(folder.recover().unwrap(), Some(Recovered::Restored(_))));

    let mode = fs::metadata(folder.path("a.json")).unwrap().permissions().mode();

    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn an_apply_that_only_kept_its_copy_is_completed() {
    let mut folder = Folder::new("complete");
    let outputs = json!([file("a.md", "One."), file("b.md", "Two."), file("c.md", "Three.")]);
    let plan = folder.plan(outputs);

    folder.apply(plan).unwrap();

    // The record says so already, and the disk lost two of the files. One of them is somebody's now.
    fs::remove_file(folder.path("a.md")).unwrap();
    folder.write("b.md", "Mine.");

    fs::create_dir(folder.path("old")).unwrap();

    let after = folder.printed();

    interrupt(
        &folder,
        &after,
        &json!([
            kept("a.md", None, Some("One.")),
            kept("b.md", None, Some("Two.")),
            kept("c.md", None, Some("Three.")),
        ]),
    );

    assert_eq!(folder.recover().unwrap(), Some(Recovered::Finished));
    assert_eq!(folder.read("a.md").unwrap(), "One.");
    assert_eq!(folder.read("b.md").unwrap(), "Mine.");
    assert_eq!(folder.read("c.md").unwrap(), "Three.");
    assert!(!folder.path("old").exists(), "nobody knows this folder any more");
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);
}

#[test]
fn an_incomplete_copy_does_not_stay() {
    let folder = Folder::new("part");
    let (state, project) = (folder.folder.join("other"), folder.folder.join("project"));

    drop(Ownership::open_in(&state, &project).unwrap());

    let name = folder.record().file_stem().unwrap().to_str().unwrap().to_owned();
    let part = state.join(format!("{name}.123.part"));
    let other = state.join(format!("{}.123.part", "f".repeat(64)));

    fs::write(&part, "s3cret").unwrap();
    fs::write(&other, "Of another folder.").unwrap();

    let _again = Ownership::open_in(&state, &project).unwrap();

    assert!(!part.exists());
    assert!(other.exists(), "another Keela can be writing it now");
}

#[test]
fn an_edit_during_the_apply_is_not_lost() {
    let mut folder = Folder::new("race");

    // Enough of them that the last one is far away when the first one is there.
    let names: Vec<_> = (0..300).map(|number| format!("{number:03}.json")).collect();

    for name in &names {
        folder.write(name, "{}");
    }

    let plan = folder.plan(names.iter().map(|name| token(name)).collect());
    let (first, last) = (folder.path(&names[0]), folder.path(&names[299]));

    let somebody = std::thread::spawn(move || {
        while fs::read_to_string(&first).unwrap() == "{}" {
            std::hint::spin_loop();
        }

        fs::write(last, "{ \"mine\": 1 }").unwrap();
    });

    let error = folder.apply(plan).unwrap_err();

    somebody.join().unwrap();

    assert!(error.to_string().contains("somebody else changed it just now"), "{error}");
    assert_eq!(folder.read(&names[0]).unwrap(), "{}");
    assert_eq!(folder.read(&names[298]).unwrap(), "{}");
    assert_eq!(folder.read(&names[299]).unwrap(), "{ \"mine\": 1 }");
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);
}

#[cfg(unix)]
#[test]
fn a_link_that_comes_after_the_plan_leads_nowhere() {
    use std::os::unix::fs::symlink;

    let mut folder = Folder::new("link");
    let outside = folder.folder.join("outside");

    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("b.md"), "Mine.").unwrap();

    // The first file could be written, and is not.
    let outputs = || json!([file("a.md", "One."), file(".desk/b.md", "One.")]);

    let plan = folder.plan(outputs());

    symlink(&outside, folder.path(".desk")).unwrap();

    assert!(matches!(folder.apply(plan), Err(ApplyError::Changed(path)) if path == ".desk/b.md"));
    assert_eq!(folder.read("a.md"), None);

    // What Keela owns goes through no link, either.
    fs::remove_file(folder.path(".desk")).unwrap();

    let plan = folder.plan(outputs());

    folder.apply(plan).unwrap();

    fs::remove_dir_all(folder.path(".desk")).unwrap();
    fs::write(outside.join("b.md"), "One.").unwrap();
    symlink(&outside, folder.path(".desk")).unwrap();

    let plan = folder.plan(json!([]));

    assert!(plan.conflicts[0].why.contains(".desk is a link"));
    assert!(matches!(folder.apply(plan), Err(ApplyError::Blocked)));
    assert_eq!(fs::read_to_string(outside.join("b.md")).unwrap(), "One.");
    assert_eq!(folder.read("a.md").unwrap(), "One.");
}

#[test]
fn an_edit_after_the_plan_is_not_overwritten_with_it() {
    let mut folder = Folder::new("edited");
    let plan = folder.plan(json!([file("a.md", "One.")]));

    folder.apply(plan).unwrap();
    folder.write("a.md", "Mine.");

    let plan = folder.plan(json!([file("b.md", "One.")]));

    assert_eq!((plan.drift.len(), plan.files.len()), (1, 1));

    folder.apply(plan).unwrap();

    assert_eq!(folder.read("a.md").unwrap(), "Mine.");

    let plan = folder.plan(json!([]));

    folder.write("b.md", "Mine, too.");

    assert!(matches!(folder.apply(plan), Err(ApplyError::Changed(path)) if path == "b.md"));
    assert_eq!(folder.read("b.md").unwrap(), "Mine, too.");
}

#[test]
fn a_folder_goes_also_when_its_file_is_gone_already() {
    let mut folder = Folder::new("empty");
    let plan = folder.plan(json!([file("a/b/c.md", "One.")]));

    folder.apply(plan).unwrap();
    fs::remove_file(folder.path("a/b/c.md")).unwrap();

    let plan = folder.plan(json!([]));

    assert!(plan.files.is_empty());

    folder.apply(plan).unwrap();

    assert!(!folder.path("a").exists());
}

#[cfg(unix)]
#[test]
fn a_file_of_keela_is_closed_when_it_gets_a_secret() {
    use std::os::unix::fs::PermissionsExt;

    let mut folder = Folder::new("closed");

    let entry = |value: Value| {
        json!([{ "entry": {
            "path": "a.json", "format": "json", "key": ["token"], "value": value
        } }])
    };

    let plan = folder.plan(entry(json!({ "text": "x" })));

    folder.apply(plan).unwrap();

    let plan = folder.plan(entry(json!({ "secret": [{ "secret": "TOKEN" }] })));

    folder.apply(plan).unwrap();

    let mode = fs::metadata(folder.path("a.json")).unwrap().permissions().mode();

    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

#[test]
fn what_an_agent_locks_is_held_for_a_change() {
    let mut folder = Folder::new("locks");

    let lock = json!({ "scope": "project", "path": "cron/jobs.json", "lock": "cron/.jobs.lock" });

    folder.locks = vec![serde_json::from_value(lock).unwrap()];

    let outputs = json!([file("cron/jobs.json", "One."), file("other.md", "Other.")]);
    let plan = folder.plan(outputs);

    folder.apply(plan).unwrap();

    assert!(
        !folder.path("cron/.jobs.lock").exists(),
        "no agent was here, and Keela leaves nothing"
    );

    folder.write("cron/.jobs.lock", "");

    let agent = fs::File::open(folder.path("cron/.jobs.lock")).unwrap();

    agent.lock().unwrap();

    // What has no lock does not wait for one.
    let plan = folder.plan(json!([file("cron/jobs.json", "One."), file("other.md", "New.")]));

    folder.apply(plan).unwrap();

    let plan = folder.plan_for(&[], json!([]));
    let error = folder.apply(plan).unwrap_err();

    assert!(matches!(&error, ApplyError::Busy(path) if path == "cron/.jobs.lock"), "{error}");
    assert_eq!(folder.read("cron/jobs.json").unwrap(), "One.");
    assert_eq!(folder.read("other.md").unwrap(), "New.");

    let plan = folder.plan_for(&[], json!([]));

    let agent = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(agent);
    });

    folder.apply(plan).unwrap();
    agent.join().unwrap();

    assert_eq!(folder.read("cron/jobs.json"), None);
    assert!(folder.ownership.beside().locks.is_empty());

    // It is free again once a change is done.
    let agent = fs::File::open(folder.path("cron/.jobs.lock")).unwrap();

    agent.try_lock().unwrap();
}

#[test]
fn what_a_person_did_for_a_file_can_be_undone_once_it_goes() {
    let mut folder = Folder::new("undone");

    let command = |name: &str, does: &str| -> Command {
        serde_json::from_value(json!({
            "words": ["desk", "add", name], "why": "So", "when": "Now",
            "undo": { "of": format!("{name}.md"), "words": ["desk", does, name], "why": "It stays" },
        }))
        .unwrap()
    };

    let undone = |plan: &Plan| {
        let left = plan.commands.iter().filter(|left| left.is_undo);

        left.map(|left| left.command.as_ref().map_or_else(String::new, Command::line))
            .collect::<Vec<_>>()
    };

    let both = json!([file("one.md", "One."), file("two.md", "Two.")]);

    folder.commands = vec![command("one", "forget"), command("two", "forget")];

    let plan = folder.plan(both.clone());

    assert_eq!(undone(&plan), [""; 0]);

    folder.apply(plan).unwrap();

    // What the plugin says now is what counts later.
    folder.commands = vec![command("one", "drop"), command("two", "s3cret")];

    let plan =
        folder.plan(json!([file("one.md", "One."), file("two.md", "Two."), token("a.json")]));

    folder.apply(plan).unwrap();

    let known: Vec<_> = folder.ownership.beside().undone;

    // One with the value of a secret is not even written down.

    assert_eq!(known.len(), 1);
    assert_eq!(known[0].undo.words, ["desk", "drop", "one"]);

    // An edit holds the file, so nothing is undone yet.
    folder.write("one.md", "Mine.");
    folder.commands.clear();

    let plan = folder.plan(json!([file("two.md", "Two.")]));

    assert_eq!(undone(&plan), [""; 0]);

    folder.apply(plan).unwrap();

    assert_eq!(folder.ownership.beside().undone.len(), 1);

    // It needs neither the setup nor the plugin, and is told until the change is made.
    folder.write("one.md", "One.");

    let plan = folder.plan_for(&[], json!([]));

    assert_eq!(undone(&plan), ["desk drop one"]);

    let command = plan.commands[0].command.as_ref().unwrap();

    assert_eq!(command.when, "Once the setup has no one.md any more");

    folder.apply(plan).unwrap();

    assert!(folder.ownership.beside().undone.is_empty());
}

/// Somebody can have put a secret into any part, and the setup that would name it is not there to say so.
#[test]
fn a_secret_that_the_setup_has_no_more_stays_covered() {
    let mut folder = Folder::new("dropped-secret");
    let plan = folder.plan(json!([file("a.md", "One.\n"), token("b.json")]));

    folder.apply(plan).unwrap();
    folder.write("a.md", "One.\nIt is s3cret.\nMine.\n");

    for _ in 0..3 {
        let plan = folder.plan(json!([file("a.md", "Two.\n")]));
        let shown = format!("{:?}", plan.drift);

        assert!(shown.contains("Mine.") && !shown.contains("s3cret"), "{shown}");

        folder.apply(plan).unwrap();

        assert_eq!(folder.remembered(), BTreeSet::from(["TOKEN".to_owned()]));
    }

    let record = fs::read_to_string(folder.record()).unwrap();

    assert!(!record.contains("s3cret"), "{record}");

    // When nobody can say what it was, it can be in any line.
    folder.value = None;

    let shown = format!("{:?}", folder.plan(json!([file("a.md", "Two.\n")])).drift);

    assert!(!shown.contains("s3cret") && !shown.contains("Mine."), "{shown}");

    // Without an edit, it can be nowhere.
    folder.write("a.md", "One.\n");

    let plan = folder.plan(json!([file("a.md", "Two.\n")]));

    folder.apply(plan).unwrap();

    assert!(folder.remembered().is_empty());
}

/// In a project, some agents read the variable themselves, and Keela writes only its name.
#[test]
fn a_secret_that_a_file_only_names_is_covered_too() {
    let mut folder = Folder::new("named-secret");

    folder.secrets = BTreeSet::from(["TOKEN".to_owned()]);

    let plan = folder.plan(json!([file("a.md", "One.\n")]));

    folder.apply(plan).unwrap();
    folder.write("a.md", "One.\nIt is s3cret.\nMine.\n");
    folder.secrets.clear();

    for _ in 0..3 {
        let plan = folder.plan(json!([file("a.md", "Two.\n")]));
        let shown = format!("{:?}", plan.drift);

        assert!(shown.contains("Mine.") && !shown.contains("s3cret"), "{shown}");

        folder.apply(plan).unwrap();
    }

    // Keela never had its value, and many people never set it.
    folder.value = None;

    let shown = format!("{:?}", folder.plan(json!([file("a.md", "Two.\n")])).drift);

    assert!(shown.contains("Mine."), "{shown}");
}

/// Each setup answers for its own secrets, so the ones of another setup keep no old name here.
#[test]
fn a_secret_goes_although_another_setup_has_one() {
    let mut folder = Folder::new("two-setups");
    let plan = folder.plan(json!([token("b.json"), file("a.md", "One.\n")]));

    folder.apply(plan).unwrap();
    folder.source = "/other.keela";

    let other = json!([{ "entry": {
        "path": "c.json", "format": "json", "key": ["token"], "value": { "secret": [{ "secret": "OTHER" }] }
    } }]);

    let plan = folder.plan(other.clone());

    folder.apply(plan).unwrap();

    assert_eq!(folder.remembered(), BTreeSet::from(["OTHER".to_owned(), "TOKEN".to_owned()]));

    folder.source = "/team.keela";

    let plan = folder.plan(json!([file("a.md", "One.\n")]));

    folder.apply(plan).unwrap();

    assert_eq!(folder.remembered(), BTreeSet::from(["OTHER".to_owned()]));
}

/// Only a secret that Keela put somewhere can be in an edit. A hook also reads variables that its agent sets.
#[test]
fn a_variable_of_a_hook_covers_nothing() {
    let mut folder = Folder::new("hook-variable");

    folder.value = None;

    folder.abilities = vec![Ability {
        kind: AbilityKind::Hook,
        name: "format".to_owned(),
        does: "sh ${PROJECT_DIR}/fmt.sh".to_owned(),
    }];

    let plan = folder.plan(json!([file("a.md", "One.\n")]));

    folder.apply(plan).unwrap();
    folder.write("a.md", "One.\nMine.\n");

    let shown = format!("{:?}", folder.plan(json!([file("a.md", "One.\n")])).drift);

    assert!(shown.contains("Mine."), "{shown}");
}

/// The value can be missing in one terminal. A command shows what somebody wrote into the setup, and not an edit.
#[test]
fn a_secret_without_a_value_hides_no_command() {
    let mut folder = Folder::new("unset-secret");
    let plan = folder.plan(json!([token("b.json"), file("one.md", "One.")]));

    folder.apply(plan).unwrap();
    folder.value = None;

    folder.commands = serde_json::from_value(json!([{
        "words": ["desk", "add", "one"], "why": "So", "when": "Now",
        "undo": { "of": "one.md", "words": ["desk", "drop", "one"], "why": "It stays" },
    }]))
    .unwrap();

    let plan = folder.plan(json!([file("one.md", "One.")]));

    assert!(plan.commands[0].command.is_some(), "{:?}", plan.commands);

    folder.apply(plan).unwrap();

    assert_eq!(folder.ownership.beside().undone.len(), 1);
}

/// Nobody could take the command back any more, only because a password manager was locked once.
#[test]
fn a_locked_password_manager_loses_no_undo() {
    let mut folder = Folder::new("locked-undo");

    folder.commands = serde_json::from_value(json!([{
        "words": ["desk", "add", "one"], "why": "So", "when": "Now",
        "undo": { "of": "one.md", "words": ["desk", "drop", "one"], "why": "It stays" },
    }]))
    .unwrap();

    let setup = json!([token("b.json"), file("one.md", "One.")]);
    let plan = folder.plan(setup.clone());

    folder.apply(plan).unwrap();

    let before = folder.ownership.beside().undone;

    assert_eq!(before.len(), 1);

    folder.value = None;
    folder.is_locked = true;

    let plan = folder.plan(setup);

    assert!(plan.commands[0].command.is_none(), "{:?}", plan.commands);
    assert_eq!(plan.beside.undone, before);
}

/// A record can have been changed, and what is in it is shown to be copied.
#[test]
fn only_a_plain_command_of_a_record_is_shown() {
    let undo = |words: Value| json!({ "of": "one.md", "words": words, "why": "It stays" });

    let changes = [
        (json!(["desk", "drop", "one"]), true),
        (json!(["desk", "a;", "sh"]), false),
        (json!(["bash", "a.sh"]), false),
        (json!([]), false),
    ];

    for (index, (words, is_shown)) in changes.into_iter().enumerate() {
        let mut folder = Folder::new(&format!("undone-record-{index}"));
        let plan = folder.plan(json!([file("one.md", "One.")]));

        folder.apply(plan).unwrap();

        let mut record: Value =
            serde_json::from_slice(&fs::read(folder.record()).unwrap()).unwrap();

        record["undone"] = json!([{ "target": "desk", "undo": undo(words.clone()) }]);
        fs::write(folder.record(), record.to_string()).unwrap();

        let (state, project) = (folder.folder.join("state"), folder.folder.join("project"));

        // The record is only free again once nothing holds it.
        folder.ownership = Ownership::open_in(&state, &folder.folder.join("other")).unwrap();
        folder.ownership = Ownership::open_in(&state, &project).unwrap();

        let left = folder.plan_for(&[], json!([])).commands;

        assert_eq!(left.len(), usize::from(is_shown), "{words}: {left:?}");
    }
}

/// A job for a file that was there before Keela would go with it, and the file stays.
#[test]
fn nothing_is_undone_for_a_file_that_was_there_before() {
    let mut folder = Folder::new("undone-theirs");

    folder.write("one.md", "One.");

    folder.commands = serde_json::from_value(json!([{
        "words": ["desk", "add", "one"], "why": "So", "when": "Now",
        "undo": { "of": "one.md", "words": ["desk", "drop", "one"], "why": "It stays" },
    }]))
    .unwrap();

    for _ in 0..2 {
        let plan = folder.plan(json!([file("one.md", "One."), file("two.md", "Two.")]));

        assert!(plan.commands.iter().all(|left| !left.is_undo), "{:?}", plan.commands);
        assert_eq!(plan.commands[0].command.as_ref().unwrap().undo, None);

        folder.apply(plan).unwrap();

        assert!(folder.ownership.beside().undone.is_empty());
    }
}

#[test]
fn a_lock_counts_as_long_as_its_plugin_names_it() {
    let mut folder = Folder::new("locks-named");

    let lock = |lock: &str| {
        let lock = json!({ "scope": "project", "path": "jobs.json", "lock": lock });

        vec![serde_json::from_value::<Lock>(lock).unwrap()]
    };

    folder.write("old.lock", "");
    folder.write("new.lock", "");
    folder.locks = lock("old.lock");

    let plan = folder.plan(json!([file("jobs.json", "One.")]));

    folder.apply(plan).unwrap();

    let old = fs::File::open(folder.path("old.lock")).unwrap();
    let new = fs::File::open(folder.path("new.lock")).unwrap();

    old.lock().unwrap();
    folder.locks = lock("new.lock");

    let plan = folder.plan(json!([file("jobs.json", "Two.")]));

    folder.apply(plan).unwrap();
    new.lock().unwrap();

    let plan = folder.plan(json!([file("jobs.json", "Three.")]));
    let error = folder.apply(plan).unwrap_err();

    assert!(matches!(&error, ApplyError::Busy(path) if path == "new.lock"), "{error}");

    // It names none any more, because it writes nothing there. What is left still goes under the last one.
    folder.locks.clear();

    let plan = folder.plan(json!([file("other.md", "One.")]));
    let error = folder.apply(plan).unwrap_err();

    assert!(matches!(&error, ApplyError::Busy(path) if path == "new.lock"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_lock_that_is_no_file_never_holds_up_a_change() {
    let mut folder = Folder::new("locks-odd");

    let lock = json!({ "scope": "project", "path": "jobs.json", "lock": "jobs.lock" });

    folder.locks = vec![serde_json::from_value(lock).unwrap()];

    let outside = folder.folder.join("outside");

    fs::write(&outside, "").unwrap();

    for make in [
        &|path: &std::path::Path| fs::create_dir(path) as std::io::Result<()>,
        &|path: &std::path::Path| std::os::unix::fs::symlink(&outside, path),
    ] as [&dyn Fn(&std::path::Path) -> std::io::Result<()>; 2]
    {
        let path = folder.path("jobs.lock");
        let _ = fs::remove_dir(&path);

        make(&path).unwrap();

        let plan = folder.plan(json!([file("jobs.json", "One.")]));
        let error = folder.apply(plan).unwrap_err();

        assert!(matches!(error, ApplyError::Locked { .. }), "{error}");
        assert_eq!(folder.read("jobs.json"), None);
    }
}

#[test]
fn an_interrupted_change_comes_back_where_a_folder_really_is() {
    let mut folder = Folder::new("restores-named");

    let real_folder = folder.folder.join("dots");

    fs::create_dir(&real_folder).unwrap();

    let real_folder = keela_host::real(&real_folder).unwrap();
    let place = |to: &std::path::Path| Some(to.to_str().unwrap().to_owned());

    folder.ownership.place("pen/deep", place(&real_folder)).unwrap();

    fs::write(real_folder.join("a.md"), "New.").unwrap();
    interrupt(&folder, NO_RECORD, &json!([kept("pen/deep/a.md", Some("Old."), Some("New."))]));

    // Without the folder, nobody can say what became of it, so the copy stays.
    let away = folder.folder.join("away");

    fs::rename(&real_folder, &away).unwrap();

    let why = folder.recover().unwrap_err().to_string();

    assert!(why.contains("Put that folder back first"), "{why}");
    assert!(folder.ownership.is_interrupted());

    fs::rename(&away, &real_folder).unwrap();

    assert!(matches!(folder.recover().unwrap(), Some(Recovered::Restored(_))));
    assert_eq!(fs::read_to_string(real_folder.join("a.md")).unwrap(), "Old.");
    assert!(!folder.path("pen").exists());
}
