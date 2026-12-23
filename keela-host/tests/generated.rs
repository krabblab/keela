//! Generated files go into a folder of their own, and nothing of anybody else is lost there.

use std::fs;
use std::path::PathBuf;

use keela_host::{Generated, GeneratedError, RECORD, Rendered, render};
use keela_target::Output;
use serde_json::{Value, from_value, json};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-generated-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();

        Self(folder)
    }

    fn put(&self, files: &[(&str, &str)]) -> Result<(), GeneratedError> {
        let files: Vec<_> = files.iter().map(|(path, text)| file(path, text)).collect();

        Generated::open(&self.0.join("build"), &files, &[self.0.join(".desk/")])?.put(&files)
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

    folder.put(&[("desk/a/one.md", "1"), ("desk/two.md", "2")]).unwrap();

    let first = folder.read(RECORD);

    folder.put(&[("desk/a/one.md", "1"), ("desk/two.md", "2")]).unwrap();

    assert_eq!(folder.read(RECORD), first);

    // A file can become a folder, and a folder that nobody needs goes away.
    folder.put(&[("desk/two.md/three.md", "3")]).unwrap();

    assert_eq!(folder.read("desk/two.md/three.md").as_deref(), Some("3"));
    assert!(!folder.0.join("build/desk/a").exists());
}

#[test]
fn what_somebody_else_made_stays() {
    let folder = Folder::new("foreign");

    folder.write("desk/mine.md", "mine");
    folder.put(&[("desk/one.md", "1")]).unwrap();

    let taken = folder.put(&[("desk/mine.md", "yours")]);

    assert!(matches!(taken, Err(GeneratedError::Foreign(path)) if path.ends_with("desk/mine.md")));
    assert_eq!(folder.read("desk/one.md").as_deref(), Some("1"));

    let below = folder.put(&[("desk/mine.md/two.md", "2")]);

    assert!(matches!(below, Err(GeneratedError::Foreign(_))));

    folder.put(&[]).unwrap();

    assert_eq!(folder.read("desk/mine.md").as_deref(), Some("mine"));
    assert_eq!(folder.read("desk/one.md"), None);
}

#[test]
fn a_changed_file_is_no_longer_of_keela() {
    let folder = Folder::new("changed");

    folder.put(&[("desk/one.md", "1")]).unwrap();
    folder.write("desk/one.md", "better");

    for files in [&[("desk/one.md", "2")][..], &[]] {
        assert!(matches!(folder.put(files), Err(GeneratedError::Changed(_))));
        assert_eq!(folder.read("desk/one.md").as_deref(), Some("better"));
    }

    // Without it, there is nothing to lose.
    fs::remove_file(folder.0.join("build/desk/one.md")).unwrap();
    folder.put(&[("desk/one.md", "2")]).unwrap();
}

#[test]
fn a_build_that_stopped_halfway_is_finished_by_the_next() {
    let folder = Folder::new("halfway");
    let new = [("desk/one.md", "2"), ("desk/two.md", "2")];

    folder.put(&new).unwrap();

    let after = folder.read(RECORD).unwrap();

    folder.put(&[("desk/one.md", "1")]).unwrap();

    // It knew both, and wrote only the first.
    let entries = |text: &str| {
        serde_json::from_str::<Value>(text).unwrap()["files"].as_array().unwrap().clone()
    };

    let both = [entries(&folder.read(RECORD).unwrap()), entries(&after)].concat();

    folder.write(RECORD, &json!({ "version": 1, "files": both }).to_string());
    folder.write("desk/one.md", "2");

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

        assert!(matches!(folder.put(&[("desk/one.md", "1")]), Err(GeneratedError::Record(_))));
    }

    assert_eq!(fs::read_to_string(&outside).unwrap(), "mine");
}

#[test]
fn nothing_goes_where_a_target_reads() {
    let folder = Folder::new("live");
    let live = [folder.0.join(".desk/"), folder.0.join("build/desk/settings.json")];

    let open = |output: &str, path: &str| {
        Generated::open(&folder.0.join(output), &[file(path, "1")], &live).map(drop)
    };

    for (output, path) in [
        (".desk", "desk/one.md"),
        (".desk/more", "desk/one.md"),
        ("new/../.desk", "desk/one.md"),
        (".", ".desk/one.md"),
        ("build", "desk/settings.json"),
    ] {
        assert!(open(output, path).is_err(), "{output} {path}");
    }

    assert!(!folder.0.join(".desk").exists() && !folder.0.join("new").exists());

    assert!(open("build", "desk/other.json").is_ok());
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

    assert!(matches!(folder.put(&[("desk/one.md", "1")]), Err(GeneratedError::Foreign(_))));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);

    // A link to where a target reads is that place.
    fs::create_dir_all(folder.0.join(".desk")).unwrap();
    symlink(folder.0.join(".desk"), folder.0.join("alias")).unwrap();

    let live = [folder.0.join(".desk/")];
    let opened = Generated::open(&folder.0.join("alias"), &[file("desk/one.md", "1")], &live);

    assert!(matches!(opened, Err(GeneratedError::Live(_))));
}

#[cfg(unix)]
#[test]
fn a_script_can_run() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("script");

    folder.put(&[("desk/a.sh", "1"), ("desk/a.md", "1")]).unwrap();

    let runs = |path: &str| {
        fs::metadata(folder.0.join("build").join(path)).unwrap().permissions().mode() & 0o100 != 0
    };

    assert!(runs("desk/a.sh") && !runs("desk/a.md"));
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
