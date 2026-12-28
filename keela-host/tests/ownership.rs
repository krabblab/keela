//! Keela remembers what it wrote, and takes no record that somebody else could have made up.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use keela_host::{Able, Made, Owned, Ownership, OwnershipError, Part};
use keela_target::{Ability, AbilityKind, Format};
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
        self.open().unwrap().remember(all(), made(), able()).unwrap();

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
        shared_with: BTreeSet::new(),
        secrets: BTreeSet::from([vec!["env".to_owned(), "PIN".to_owned()]]),
    }
}

/// What takes a command back for a file.
fn undone(of: &str, words: &[&str]) -> Value {
    json!([{ "target": "desk", "undo": { "of": of, "words": words, "why": "Its job stays" } }])
}

fn all() -> Vec<Owned> {
    let key = |last: &str| vec!["mcp".to_owned(), last.to_owned()];

    let path = || ".desk/settings.json".to_owned();

    [
        Part::File { path: ".desk/agents/a.md".to_owned() },
        Part::Section { path: "DESK.md".to_owned(), name: "keela".to_owned() },
        Part::Entry { path: path(), format: Format::Json, key: key("files") },
        Part::Item { path: path(), format: Format::Json, key: key("list") },
        Part::Item { path: path(), format: Format::Json, key: key("list") },
    ]
    .map(owned)
    .to_vec()
}

fn made() -> BTreeSet<Made> {
    let made = |path: &str, key: &[&str]| Made {
        path: path.to_owned(),
        key: key.iter().map(|name| (*name).to_owned()).collect(),
    };

    BTreeSet::from([
        made(".desk/settings.json", &["mcp"]),
        made(".desk/settings.json", &["mcp", "list"]),
        made("DESK.md", &[]),
    ])
}

fn able() -> Vec<Able> {
    let ability = Ability {
        kind: AbilityKind::Server,
        name: "files".to_owned(),
        does: "runs `files`".to_owned(),
    };

    vec![Able {
        target: "desk".to_owned(),
        source: "/setups/main.keela".to_owned(),
        ability,
        is_waiting: true,
    }]
}

#[test]
fn a_record_that_names_no_secrets_can_have_one_everywhere() {
    let folder = Folder::new("unnamed-secrets");

    let ownership = folder.changed(|record| {
        record["owned"][0].as_object_mut().unwrap().remove("secrets");
    });

    assert_eq!(ownership.unwrap().owned()[0].secrets, BTreeSet::from([Vec::new()]));
}

#[test]
fn what_is_written_down_is_there_again() {
    let folder = Folder::new("again");

    let mut first = folder.open().unwrap();
    let salt = first.salt().to_owned();

    assert_eq!(first.owned(), []);

    first.remember(all(), made(), able()).unwrap();
    drop(first);

    let mut second = folder.open().unwrap();

    assert_eq!(second.owned(), all());
    assert_eq!(*second.made(), made());
    assert_eq!(second.able(), able());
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

    second.remember(Vec::new(), BTreeSet::new(), Vec::new()).unwrap();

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

    let changes: [(&str, Change); 31] = [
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
        ("control", |record| record["owned"][2]["part"]["entry"]["key"] = json!(["a\u{1}b"])),
        ("long", |record| record["owned"][2]["part"]["entry"]["key"] = json!(vec!["a"; 51])),
        ("above", |record| record["owned"][2]["part"]["entry"]["key"] = json!(["mcp"])),
        ("list", |record| record["owned"][2]["part"]["entry"]["key"] = json!(["mcp", "list"])),
        ("format", |record| record["owned"][2]["part"]["entry"]["format"] = json!("toml")),
        ("section", |record| {
            record["owned"][1]["part"]["section"]["path"] = json!(".desk/settings.json");
            record["made"] = json!([]);
        }),
        ("below", |record| record["owned"][0]["part"]["file"]["path"] = json!("DESK.md/a")),
        ("made nowhere", |record| record["made"][0]["path"] = json!("other.json")),
        ("made of an entry", |record| record["made"][0]["key"] = json!(["mcp", "files"])),
        ("made of a file", |record| {
            record["made"][0] = json!({ "path": ".desk/agents/a.md", "key": [] });
        }),
        ("unended whole", |record| {
            record["unended"] = json!({ ".desk/agents/a.md": "0".repeat(64) })
        }),
        ("unended print", |record| record["unended"] = json!({ "DESK.md": "a = 1" })),
        ("able of nobody", |record| record["able"][0]["source"] = json!("/other.keela")),
        ("able twice", |record| {
            let first = record["able"][0].clone();

            record["able"].as_array_mut().unwrap().push(first);
        }),
        ("undone with two commands", |record| {
            record["undone"] = undone(".desk/agents/a.md", &["desk", "a;", "sh"]);
        }),
        ("undone with a shell", |record| {
            record["undone"] = undone(".desk/agents/a.md", &["bash", "a.sh"]);
        }),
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

    let folder = Folder::new("undone");

    let found = folder.changed(|record| {
        record["undone"] = undone(".desk/agents/a.md", &["desk", "drop", "a"]);
    });

    assert_eq!(found.unwrap().beside().undone.len(), 1);

    let folder = Folder::new("text");

    folder.open().unwrap().remember(all(), made(), able()).unwrap();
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

    first.remember(all(), made(), able()).unwrap();

    let wrong = owned(Part::File { path: "../a".to_owned() });

    assert!(first.remember(vec![wrong], BTreeSet::new(), Vec::new()).is_err());

    let large = Owned { source: "a".repeat(17_000_000), ..all().remove(0) };
    let found = first.remember(vec![large], BTreeSet::new(), Vec::new()).unwrap_err().to_string();

    assert!(found.contains("too large"), "{found}");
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

    folder.open().unwrap().remember(all(), made(), able()).unwrap();
    symlink("project", folder.0.join("link")).unwrap();

    let open = |root: &std::path::Path| Ownership::open_in(&state, root);

    assert_eq!(open(&folder.0.join("link")).unwrap().owned(), all());

    fs::set_permissions(&state, fs::Permissions::from_mode(0o777)).unwrap();

    let found = open(&folder.project()).unwrap_err().to_string();

    assert!(found.contains("nobody else may open it"), "{found}");
}
