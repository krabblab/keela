//! Generated files go into a folder of their own, and nothing of anybody else is lost there.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use keela_host::{Generated, GeneratedError, RECORD, Rendered, render};
use keela_target::{Description, Output};
use serde_json::{Value, from_value, json};

/// Every build of a user waits for the same lock, and on a slow disk so many tests at once wait too long for it.
static TURN: Mutex<()> = Mutex::new(());

struct Folder(PathBuf, #[expect(dead_code, reason = "it is only held")] MutexGuard<'static, ()>);

impl Folder {
    fn new(name: &str) -> Self {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = format!("keela-generated-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();

        Self(folder, turn)
    }

    fn put(&self, files: &[(&str, &str)]) -> Result<(), GeneratedError> {
        self.put_into("build", files)
    }

    fn put_into(&self, output: &str, files: &[(&str, &str)]) -> Result<(), GeneratedError> {
        let files: Vec<_> = files.iter().map(|(path, text)| file(path, text)).collect();

        Generated::put(&self.0.join(output), &files, &[desk()], &[self.0.join("project")])
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join("build").join(path)).ok()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join("build").join(path);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A target that reads `.desk/`, and here everything in `any/` to keep the paths short.
fn desk() -> Description {
    let place = |path| json!({ "scope": "project", "path": path });

    from_value(json!({
        "name": "desk", "title": "Desk", "version": "1", "features": [], "options": [],
        "places": [place(".desk/"), place("any/")]
    }))
    .unwrap()
}

fn file(path: &str, text: &str) -> Rendered {
    Rendered {
        path: path.to_owned(),
        text: text.to_owned(),
        is_executable: path.ends_with(".sh"),
        is_shared: false,
        secrets: Default::default(),
    }
}

fn rendered(outputs: &Value) -> Vec<Rendered> {
    let outputs: Vec<Output> = from_value(outputs.clone()).unwrap();

    render(&outputs, |name| format!("${{{name}}}"))
}

#[test]
fn the_folder_holds_what_was_built_last() {
    let folder = Folder::new("last");

    folder.put(&[("desk/any/a/one.md", "1"), ("desk/any/two.md", "2")]).unwrap();

    let first = folder.read(RECORD);

    folder.put(&[("desk/any/a/one.md", "1"), ("desk/any/two.md", "2")]).unwrap();

    assert_eq!(folder.read(RECORD), first);

    // A file can become a folder, and a folder that nobody needs goes away.
    folder.put(&[("desk/any/two.md/three.md", "3")]).unwrap();

    assert_eq!(folder.read("desk/any/two.md/three.md").as_deref(), Some("3"));
    assert!(!folder.0.join("build/desk/any/a").exists());
}

#[test]
fn what_somebody_else_made_stays() {
    let folder = Folder::new("foreign");

    folder.write("desk/any/mine.md", "mine");
    folder.put(&[("desk/any/one.md", "1")]).unwrap();

    let taken = folder.put(&[("desk/any/mine.md", "yours")]);

    assert!(
        matches!(taken, Err(GeneratedError::Foreign(path)) if path.ends_with("desk/any/mine.md"))
    );

    assert_eq!(folder.read("desk/any/one.md").as_deref(), Some("1"));

    let below = folder.put(&[("desk/any/mine.md/two.md", "2")]);

    assert!(matches!(below, Err(GeneratedError::Foreign(_))));

    folder.put(&[]).unwrap();

    assert_eq!(folder.read("desk/any/mine.md").as_deref(), Some("mine"));
    assert_eq!(folder.read("desk/any/one.md"), None);
}

#[test]
fn a_changed_file_is_no_longer_of_keela() {
    let folder = Folder::new("changed");

    folder.put(&[("desk/any/one.md", "1")]).unwrap();
    folder.write("desk/any/one.md", "better");

    for files in [&[("desk/any/one.md", "2")][..], &[]] {
        assert!(matches!(folder.put(files), Err(GeneratedError::Changed(_))));
        assert_eq!(folder.read("desk/any/one.md").as_deref(), Some("better"));
    }

    // Without it, there is nothing to lose.
    fs::remove_file(folder.0.join("build/desk/any/one.md")).unwrap();
    folder.put(&[("desk/any/one.md", "2")]).unwrap();
}

#[test]
fn a_build_that_stopped_halfway_is_finished_by_the_next() {
    let folder = Folder::new("halfway");
    let new = [("desk/any/one.md", "2"), ("desk/any/two.md", "2")];

    folder.put(&new).unwrap();

    let after = folder.read(RECORD).unwrap();

    folder.put(&[("desk/any/one.md", "1")]).unwrap();

    // It knew both, and wrote only the first.
    let entries = |text: &str| {
        serde_json::from_str::<Value>(text).unwrap()["files"].as_array().unwrap().clone()
    };

    let both = [entries(&folder.read(RECORD).unwrap()), entries(&after)].concat();

    folder.write(RECORD, &json!({ "version": 1, "files": both }).to_string());
    folder.write("desk/any/one.md", "2");

    folder.put(&new).unwrap();

    assert_eq!(folder.read(RECORD).unwrap(), after);
}

#[test]
fn a_record_is_not_trusted() {
    let folder = Folder::new("record");
    let outside = folder.0.join("outside.md");

    fs::write(&outside, "mine").unwrap();

    let sum = "a".repeat(64);

    let named = |version, path: &str| {
        json!({ "version": version, "files": [{ "path": path, "sha256": sum }] }).to_string()
    };

    for record in ["{".to_owned(), named(2, "a.md"), named(1, "../outside.md"), named(1, "/a.md")] {
        folder.write(RECORD, &record);

        assert!(matches!(folder.put(&[("desk/any/one.md", "1")]), Err(GeneratedError::Record(_))));
    }

    assert_eq!(fs::read_to_string(&outside).unwrap(), "mine");
}

#[test]
fn nothing_goes_where_a_target_reads() {
    let folder = Folder::new("live");

    for output in [
        ".desk",
        ".desk/more",
        ".DESK",
        "new/../.desk",
        "project/.desk",
        // A project can have the folder far inside.
        "deep/er/.desk/more",
    ] {
        for files in [&[("desk/any/one.md", "1")][..], &[]] {
            assert!(folder.put_into(output, files).is_err(), "{output}");
        }
    }

    // The folder of a target can be a project itself.
    let built = Generated::put(
        &folder.0,
        &[file("desk/.desk/one.md", "1")],
        &[desk()],
        &[folder.0.join("desk")],
    );

    assert!(matches!(built, Err(GeneratedError::Live(_))));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn nothing_goes_where_a_pattern_of_a_target_reads() {
    let folder = Folder::new("pattern");
    let mut desk = desk();

    desk.places[0].path = ".desk/*.Desk.toml".to_owned();

    let project = folder.0.join("desk");

    let put = |path: &str| {
        Generated::put(
            &folder.0,
            &[file(path, "1")],
            &[desk.clone()],
            std::slice::from_ref(&project),
        )
    };

    for path in ["desk/.desk/deep.Desk.toml", "desk/.DESK/Deep.desk.TOML"] {
        let shown = match put(path) {
            Err(GeneratedError::Live(shown)) => shown,
            other => panic!("{path}: {other:?}"),
        };

        assert!(shown.ends_with("desk/.desk/*.Desk.toml"), "{path}");
    }

    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);

    // A link in there makes a target read what is somewhere else, also when that is yet to be made.
    #[cfg(unix)]
    {
        fs::create_dir_all(project.join(".desk")).unwrap();

        std::os::unix::fs::symlink(
            folder.0.join("out/desk/any/one.md"),
            project.join(".desk/deep.Desk.toml"),
        )
        .unwrap();

        let output = folder.0.join("out");

        let put = || {
            let files = [file("desk/any/one.md", "1")];

            Generated::put(&output, &files, &[desk.clone()], std::slice::from_ref(&project))
        };

        assert!(
            matches!(put(), Err(GeneratedError::Live(shown)) if shown.ends_with("deep.Desk.toml"))
        );

        fs::create_dir_all(output.join("desk/any")).unwrap();
        fs::write(output.join("desk/any/one.md"), "mine").unwrap();

        assert!(matches!(put(), Err(GeneratedError::Live(_))));
        assert_eq!(fs::read_to_string(output.join("desk/any/one.md")).unwrap(), "mine");

        fs::remove_dir_all(&output).unwrap();
        fs::remove_dir_all(&project).unwrap();
    }

    // Another folder of the same target is no place that it reads.
    Generated::put(&folder.0, &[file("desk/any/one.md", "1")], &[desk], &[]).unwrap();
}

#[test]
fn a_record_of_somebody_else_removes_nothing() {
    let folder = Folder::new("forged");
    let paths = [".desk/own.md", "src/x.txt", "desk/readme.md", "any/a.md"];

    for path in paths {
        folder.write(path, "mine");
    }

    // The checksums are right, because everybody can work them out.
    for path in paths {
        let sum = "3fd30542fe3f61b14bd4a4b2dc0b6fb30fa6f63ebce52dd1778aaa8c4dc02cff";
        let record = json!({ "version": 1, "files": [{ "path": path, "sha256": sum }] });

        folder.write(RECORD, &record.to_string());

        assert!(matches!(folder.put(&[]), Err(GeneratedError::Record(_))), "{path}");
        assert_eq!(folder.read(path).as_deref(), Some("mine"));
    }
}

#[test]
fn a_folder_of_keela_can_become_a_file() {
    let folder = Folder::new("becomes");

    folder.put(&[("desk/any/a/b/one.md", "1"), ("desk/any/a/two.md", "2")]).unwrap();
    folder.write("desk/any/a/b/mine.md", "mine");

    assert!(matches!(folder.put(&[("desk/any/a", "3")]), Err(GeneratedError::Foreign(_))));

    fs::remove_file(folder.0.join("build/desk/any/a/b/mine.md")).unwrap();
    folder.put(&[("desk/any/a", "3")]).unwrap();

    assert_eq!(folder.read("desk/any/a").as_deref(), Some("3"));
}

#[test]
fn a_build_that_stopped_while_it_removed_is_finished_too() {
    let folder = Folder::new("removing");
    let old = [("desk/any/a/b/one.md", "1"), ("desk/any/a/two.md", "2")];

    folder.put(&old).unwrap();
    fs::remove_file(folder.0.join("build/desk/any/a/b/one.md")).unwrap();

    // The record still has both, and an empty folder is left.
    folder.put(&[("desk/any/a", "3")]).unwrap();

    assert_eq!(folder.read("desk/any/a").as_deref(), Some("3"));

    fs::remove_file(folder.0.join("build/desk/any/a")).unwrap();
    folder.put(&old).unwrap();

    assert_eq!(folder.read("desk/any/a/two.md").as_deref(), Some("2"));

    fs::create_dir_all(folder.0.join("build/desk/any/mine")).unwrap();

    assert!(matches!(folder.put(&[("desk/any/mine", "3")]), Err(GeneratedError::Foreign(_))));
}

#[test]
fn a_name_in_other_letters_is_new() {
    let folder = Folder::new("letters");

    folder.put(&[("desk/any/one.md", "1")]).unwrap();
    folder.put(&[("desk/any/One.md", "2")]).unwrap();

    let names: Vec<_> = fs::read_dir(folder.0.join("build/desk/any")).unwrap().collect();

    assert_eq!(names.len(), 1);
    assert_eq!(folder.read("desk/any/One.md").as_deref(), Some("2"));
}

#[test]
fn many_builds_at_once_leave_the_folder_of_one() {
    let folder = Folder::new("many");

    std::thread::scope(|scope| {
        for name in ["one", "two", "three", "four"] {
            let folder = &folder;

            scope.spawn(move || {
                let path = format!("desk/any/{name}.md");

                (0..5).for_each(|_| folder.put(&[(path.as_str(), name)]).unwrap());
            });
        }
    });

    // Nothing stays that no record knows.
    folder.put(&[]).unwrap();

    assert!(!folder.0.join("build/desk").exists());
}

#[test]
fn what_a_stopped_build_left_is_no_problem() {
    let folder = Folder::new("part");

    folder.write(".keela-build.part", "half");
    folder.put(&[("desk/any/one.md", "1")]).unwrap();

    assert!(!folder.0.join("build/.keela-build.part").exists());
}

#[cfg(unix)]
#[test]
fn a_link_leads_nowhere_else() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("link");
    let elsewhere = folder.0.join("elsewhere");

    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(folder.0.join("build")).unwrap();
    symlink(&elsewhere, folder.0.join("build/desk")).unwrap();

    assert!(matches!(folder.put(&[("desk/any/one.md", "1")]), Err(GeneratedError::Foreign(_))));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);

    // A record of somebody else cannot use one either.
    fs::remove_file(folder.0.join("build/desk")).unwrap();
    symlink(".", folder.0.join("build/desk")).unwrap();
    folder.put_into("other", &[("desk/any/a.md", "mine")]).unwrap();
    folder.write("any/a.md", "mine");
    fs::copy(folder.0.join("other").join(RECORD), folder.0.join("build").join(RECORD)).unwrap();

    assert!(matches!(folder.put(&[]), Err(GeneratedError::Foreign(_))));
    assert_eq!(folder.read("any/a.md").as_deref(), Some("mine"));

    // A link to where a target reads is that place.
    fs::create_dir_all(folder.0.join(".desk")).unwrap();
    symlink(folder.0.join(".desk"), folder.0.join("alias")).unwrap();

    let opened = folder.put_into("alias", &[("desk/any/one.md", "1")]);

    assert!(matches!(opened, Err(GeneratedError::Live(_))));
}

#[cfg(unix)]
#[test]
fn a_script_can_run() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("script");

    folder.put(&[("desk/any/a.sh", "1"), ("desk/any/a.md", "1")]).unwrap();

    let runs = |path: &str| {
        fs::metadata(folder.0.join("build").join(path)).unwrap().permissions().mode() & 0o100 != 0
    };

    assert!(runs("desk/any/a.sh") && !runs("desk/any/a.md"));
}

#[test]
fn entries_become_one_json_file() {
    let files = rendered(&json!([
        { "entry": { "path": "a.json", "format": "json", "key": ["b", "c"], "value": { "map": [
            ["quote", { "text": "\"\n" }],
            ["whole", { "int": 3 }],
            ["exact", { "decimal": "0.10" }],
            ["none", { "list": [] }]
        ] } } },
        { "item": { "path": "a.json", "format": "json", "key": ["b", "list"], "value": { "bool": true } } },
        { "item": { "path": "a.json", "format": "json", "key": ["b", "list"], "value": { "bool": false } } }
    ]));

    let text = r#"{
  "b": {
    "c": {
      "quote": "\"\n",
      "whole": 3,
      "exact": 0.10,
      "none": []
    },
    "list": [
      true,
      false
    ]
  }
}
"#;

    assert_eq!(files.len(), 1);
    assert_eq!(files[0].text, text);
    assert!(files[0].is_shared);
}

#[test]
fn entries_become_one_yaml_file_and_one_with_variables() {
    let files = rendered(&json!([
        { "entry": { "path": "a.yaml", "format": "yaml", "key": ["servers", "b.c"], "value": { "map": [
            ["command", { "text": "run \"it\"" }]
        ] } } },
        { "item": { "path": "a.yaml", "format": "yaml", "key": ["hooks"], "value": { "map": [["at", { "int": 1 }]] } } },
        { "entry": { "path": ".env", "format": "env", "key": ["KEY"], "value": { "secret": [{ "secret": "TOKEN" }] } } },
        { "entry": { "path": ".env", "format": "env", "key": ["LEVEL"], "value": { "text": "low" } } }
    ]));

    assert_eq!(files[0].text, "KEY=\"${TOKEN}\"\nLEVEL=low\n");

    let yaml = "servers:\n  \"b.c\":\n    command: \"run \\\"it\\\"\"\nhooks:\n  - at: 1\n";

    assert_eq!(files[1].text, yaml);
}

#[test]
fn entries_become_one_toml_file() {
    let files = rendered(&json!([
        { "entry": { "path": "a.toml", "format": "toml", "key": ["servers", "b.c"], "value": { "map": [
            ["command", { "text": "run \"it\"" }],
            ["size", { "decimal": "2" }],
            ["environment", { "map": [["KEY", { "secret": [{ "text": "Bearer " }, { "secret": "TOKEN" }] }]] }]
        ] } } },
        { "entry": { "path": "a.toml", "format": "toml", "key": ["model"], "value": { "text": "d" } } },
        { "item": { "path": "a.toml", "format": "toml", "key": ["hooks"], "value": { "map": [["on", { "int": 1 }]] } } }
    ]));

    let text = r#"model = "d"

[servers."b.c"]
command = 'run "it"'
size = 2.0

[servers."b.c".environment]
KEY = "Bearer ${TOKEN}"

[[hooks]]
on = 1
"#;

    assert_eq!(files[0].text, text);
    assert_eq!(files[0].secrets.iter().collect::<Vec<_>>(), ["TOKEN"]);
}

#[test]
fn a_file_and_a_section_are_plain_text() {
    let files = rendered(&json!([
        { "section": { "path": "b.md", "text": "Hello" } },
        { "file": { "path": "a.sh", "text": "run", "is_executable": true } }
    ]));

    assert_eq!(files[0], Rendered { is_executable: true, ..file("a.sh", "run") });
    assert_eq!(files[1], Rendered { is_shared: true, ..file("b.md", "Hello\n") });
}
