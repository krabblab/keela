//! Keela remembers what it wrote, and takes no record that somebody else could have made up.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use keela_host::{Owned, Ownership, OwnershipError, Part};
use keela_target::Format;
use serde_json::{Value, json};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-ownership-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("project")).unwrap();

        Self(folder)
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    fn open(&self) -> Result<Ownership, OwnershipError> {
        Ownership::open_in(&self.0.join("state"), &self.project())
    }

    fn record(&self) -> PathBuf {
        let mut files =
            fs::read_dir(self.0.join("state")).unwrap().map(|file| file.unwrap().path());

        files.find(|file| file.extension().is_some_and(|ending| ending == "json")).unwrap()
    }

    /// Writes one thing down, changes the record, and opens it again.
    fn changed(&self, change: impl FnOnce(&mut Value)) -> Result<Ownership, OwnershipError> {
        self.open().unwrap().remember(all()).unwrap();

        let path = self.record();
        let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();

        change(&mut record);
        fs::write(path, record.to_string()).unwrap();

        self.open()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn owned(part: Part) -> Owned {
    Owned {
        target: "desk".to_owned(),
        source: "/setups/main.keela".to_owned(),
        part,
        prints: BTreeSet::from(["0".repeat(64)]),
    }
}

fn all() -> Vec<Owned> {
    let key = || vec!["mcp".to_owned(), "files".to_owned()];

    let path = || ".desk/settings.json".to_owned();

    [
        Part::File { path: ".desk/agents/a.md".to_owned() },
        Part::Section { path: "DESK.md".to_owned(), name: "keela".to_owned(), is_new: true },
        Part::Entry { path: path(), format: Format::Json, key: key(), made: 1, is_new: false },
        Part::Item { path: path(), format: Format::Json, key: key(), made: 2, is_new: false },
        Part::Item { path: path(), format: Format::Json, key: key(), made: 0, is_new: false },
    ]
    .map(owned)
    .to_vec()
}

#[test]
fn what_is_written_down_is_there_again() {
    let folder = Folder::new("again");

    let mut first = folder.open().unwrap();
    let salt = first.salt().to_owned();

    assert_eq!(first.owned(), []);

    first.remember(all()).unwrap();
    drop(first);

    let mut second = folder.open().unwrap();

    assert_eq!(second.owned(), all());
    assert_eq!(second.salt(), salt);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(fs::metadata(folder.record()).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // Another folder has its own, and nobody can compare the two.
    fs::create_dir(folder.0.join("other")).unwrap();

    let other = Ownership::open_in(&folder.0.join("state"), &folder.0.join("other")).unwrap();

    assert_eq!(other.owned(), []);
    assert_ne!(other.salt(), salt);

    let record = folder.record();

    second.remember(Vec::new()).unwrap();

    assert!(!record.exists());
}

#[test]
fn another_version_is_refused_by_its_number() {
    let folder = Folder::new("version");

    let found = folder.changed(|record| *record = json!({ "version": 2, "other": [] }));

    let Err(OwnershipError::Version { version: 2, .. }) = found else { panic!("{found:?}") };

    assert!(found.unwrap_err().to_string().contains("this Keela knows version 1"));

    // It is still there for the Keela that wrote it.

    assert!(fs::read_to_string(folder.record()).unwrap().contains("other"));
}

#[test]
fn a_record_that_keela_did_not_write_like_this_is_refused() {
    type Change = fn(&mut Value);

    let changes: [(&str, Change); 16] = [
        ("root", |record| record["root"] = json!("/")),
        ("salt", |record| record["salt"] = json!("")),
        ("field", |record| record["more"] = json!(1)),
        ("missing", |record| *record = json!({ "version": 1 })),
        ("outside", |record| record["owned"][0]["part"]["file"]["path"] = json!("../key")),
        ("whole", |record| record["owned"][0]["part"]["file"]["path"] = json!("/etc/passwd")),
        ("windows", |record| record["owned"][0]["part"]["file"]["path"] = json!("a\\..\\b")),
        ("print", |record| record["owned"][0]["prints"] = json!(["no"])),
        ("no prints", |record| record["owned"][0]["prints"] = json!([])),
        ("target", |record| record["owned"][0]["target"] = json!("a b")),
        ("name", |record| record["owned"][1]["part"]["section"]["name"] = json!("a -->")),
        ("no key", |record| record["owned"][2]["part"]["entry"]["key"] = json!([])),
        ("made", |record| record["owned"][2]["part"]["entry"]["made"] = json!(2)),
        ("twice", |record| {
            let first = record["owned"][0].clone();

            record["owned"].as_array_mut().unwrap().push(first);
        }),
        ("two ways", |record| {
            record["owned"][0]["part"]["file"]["path"] = json!(".desk/Settings.json");
        }),
        ("kind", |record| record["owned"][0]["part"] = json!({ "folder": { "path": "a" } })),
    ];

    for (name, change) in changes {
        let folder = Folder::new("damaged");
        let found = folder.changed(change);

        assert!(matches!(found, Err(OwnershipError::Damaged(_))), "{name}: {found:?}");
    }

    let folder = Folder::new("text");

    folder.open().unwrap().remember(all()).unwrap();
    fs::write(folder.record(), "[".repeat(1_000_000)).unwrap();

    assert!(matches!(folder.open(), Err(OwnershipError::Damaged(_))));

    assert!(
        matches!(folder.open(), Err(OwnershipError::Damaged(_))),
        "nothing repairs it in silence"
    );
}

#[test]
fn only_one_keela_has_it_at_a_time_and_a_mistake_leaves_the_old_one() {
    let folder = Folder::new("lock");
    let mut first = folder.open().unwrap();

    first.remember(all()).unwrap();

    let wrong = owned(Part::File { path: "../a".to_owned() });

    assert!(first.remember(vec![wrong]).is_err());
    assert_eq!(first.owned(), all());

    assert!(matches!(folder.open(), Err(OwnershipError::Busy)));

    drop(first);

    assert_eq!(folder.open().unwrap().owned(), all());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_has_the_same_record_and_an_open_folder_none() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let folder = Folder::new("link");
    let state = folder.0.join("state");

    folder.open().unwrap().remember(all()).unwrap();
    symlink("project", folder.0.join("link")).unwrap();

    let open = |root: &Path| Ownership::open_in(&state, root);

    assert_eq!(open(&folder.0.join("link")).unwrap().owned(), all());

    fs::set_permissions(&state, fs::Permissions::from_mode(0o777)).unwrap();

    let found = open(&folder.project()).unwrap_err().to_string();

    assert!(found.contains("others can write there"), "{found}");
}
