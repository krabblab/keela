//! An apply does all of a plan or nothing, and leaves no copy of a secret behind.

use std::fs;
use std::path::PathBuf;

use keela_host::{
    ApplyError, Ownership, Plan, PlanRequest, Recovered, Wanted, apply, plan, recover,
};

use serde_json::{Value, json};

struct Folder {
    folder: PathBuf,
    ownership: Ownership,
}

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-apply-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("project")).unwrap();

        let ownership = Ownership::open_in(&folder.join("state"), &folder.join("project"));

        Self { folder, ownership: ownership.unwrap() }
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
        let root = self.path("");

        let wanted = Wanted {
            target: "desk".to_owned(),
            outputs: serde_json::from_value(outputs).unwrap(),
            abilities: Vec::new(),
        };

        let request = PlanRequest {
            root: &root,
            source: "/team.keela",
            section: "team",
            wanted: &[wanted],
            only: None,
        };

        plan(&request, &self.ownership, |_| Some("s3cret".to_owned())).unwrap()
    }

    fn apply(&mut self, plan: Plan) -> Result<(), ApplyError> {
        apply(&self.folder.join("project"), &plan, &mut self.ownership)
    }

    fn recover(&mut self) -> Result<Option<Recovered>, ApplyError> {
        recover(&self.folder.join("project"), &mut self.ownership)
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
}

/// Makes the copy that a Keela leaves behind when its machine stops in the middle.
fn interrupt(folder: &Folder, files: &Value) {
    let state = fs::read_dir(folder.folder.join("state")).unwrap();
    let lock = state.map(|entry| entry.unwrap().path());
    let lock = lock.filter(|path| path.file_stem().is_some_and(|name| name.len() == 64));
    let lock = lock.last().unwrap();

    let copy = json!({ "after": "0".repeat(64), "files": files, "folders": ["d"] });

    fs::write(lock.with_extension("copy"), copy.to_string()).unwrap();
}

#[test]
fn an_interrupted_apply_is_found_and_undone() {
    let mut folder = Folder::new("crash");

    assert_eq!(folder.recover().unwrap(), None);

    let files = json!([
        { "path": "a.md", "before": "Old.", "after": "New.", "mode": null },
        { "path": "b.md", "before": "Old.", "after": null, "mode": null },
        { "path": "c.md", "before": "Old.", "after": "New.", "mode": null },
        { "path": "d/e.md", "before": null, "after": "New.", "mode": null },
    ]);

    // The first two and the last one were done.
    folder.write("a.md", "New.");
    folder.write("c.md", "Old.");
    folder.write("d/e.md", "New.");
    interrupt(&folder, &files);

    assert!(folder.ownership.is_interrupted());

    let plan = folder.plan(json!([file("f.md", "One.")]));

    assert!(matches!(folder.apply(plan), Err(ApplyError::Interrupted)));

    let Some(Recovered::Restored(paths)) = folder.recover().unwrap() else { panic!() };

    assert_eq!(paths, ["a.md", "b.md", "c.md", "d/e.md"]);

    for path in ["a.md", "b.md", "c.md"] {
        assert_eq!(folder.read(path).unwrap(), "Old.");
    }

    assert!(!folder.path("d").exists());
    assert_eq!(folder.copies(), [] as [PathBuf; 0]);

    // What somebody wrote since then stays, and so does the copy.
    folder.write("a.md", "Newer.");
    interrupt(&folder, &files);

    let error = folder.recover().unwrap_err().to_string();

    assert!(error.contains("could not be put back: a.md"), "{error}");
    assert_eq!(folder.read("a.md").unwrap(), "Newer.");
    assert_eq!(folder.copies().len(), 1);

    // A copy is only a file, and can lead nowhere else.
    interrupt(&folder, &json!([{ "path": "../a", "before": "x", "after": null, "mode": null }]));

    assert!(folder.recover().unwrap_err().to_string().contains("damaged"));
    assert!(!folder.folder.join("a").exists());
}
