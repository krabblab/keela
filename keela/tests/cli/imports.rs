//! Importing repositories on the command line, as the person who does it sees it.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

#[path = "../../../keela-host/tests/repository/mod.rs"]
mod repository;

use repository::Repositories;

use super::{Folder, paper};

#[cfg(target_os = "linux")]
use super::in_terminal;

#[cfg(target_os = "linux")]
use keela_host::checksum;

/// A project with a home of its own, whose Git finds `https://git.test/` in this folder.
struct Importer {
    folder: Folder,
    repositories: Repositories,
}

impl Importer {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = Folder::new(name, files);
        let repositories = Repositories::new(&folder.0.join("elsewhere"));

        Self { folder, repositories }
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        let path = std::env::var("PATH").unwrap();
        let ours = self.repositories.git();
        let ours = ours.parent().unwrap().display();

        let output = self
            .folder
            .command(arguments)
            .env("PATH", format!("{ours}:{path}"))
            .env("TICKETS_TOKEN", "hunter2")
            .output()
            .unwrap();

        let text = |bytes| String::from_utf8(bytes).unwrap();

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    }

    /// Where Keela keeps what was fetched, which macOS has a folder of its own for.
    fn imports(&self) -> PathBuf {
        let caches = if cfg!(target_os = "macos") { "Library/Caches" } else { "" };

        self.folder.0.join(".cache").join(caches).join("keela/imports")
    }

    /// The files with what was fetched.
    fn kept(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.imports()).unwrap();
        let paths = entries.map(|entry| entry.unwrap().path());

        paths.filter(|path| path.extension().is_some_and(|end| end == "json")).collect()
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.folder.0.join(name), text).unwrap();
    }

    /// From here on, nothing may call Git in a way that lets it reach another computer.
    fn go_offline(&self) {
        let called = self.folder.0.join("called");

        self.repositories.set_git(&format!("[ -z \"$allowed\" ] || touch '{}'", called.display()));
    }

    fn is_offline(&self) -> bool {
        !self.folder.0.join("called").exists()
    }
}

const SHARED: &[(&str, &str)] = &[
    (
        "team/reviewer.keela",
        "use team.style.rules\n\n\
         mcp tickets { run = [\"tickets\"], environment = { \"TOKEN\" = secret(\"TICKETS_TOKEN\") } }\n\n\
         pub agent reviewer {\n  targets = [paper]\n  instructions = rules\n  mcp = [tickets]\n}\n",
    ),
    ("team/style.keela", "pub const rules = \"Look for bugs first.\"\n"),
    ("README.md", "# Setup\n"),
];

#[test]
fn an_import_pins_a_commit_and_its_checksum() {
    let place = Importer::new("imports", &[("main.keela", "// My team.\n\nconst a = 1\n")]);
    let ada = place.repositories.add("agent-setup");
    let first = ada.commit(SHARED);

    ada.run(&["tag", "v1"], "");

    let second = ada.commit(&[("team/style.keela", "pub const rules = \"Be kind.\"\n")]);
    let address = "https://git.test/agent-setup";

    let (code, result, said) = place.run(&["import", "add", address, "--revision", "v1"]);

    assert_eq!(code, 0, "{said}");
    assert_eq!(said, format!("Asking {address}\nFetching {address} at {first}\n"));

    let lock: serde_json::Value = serde_json::from_str(&place.folder.read("keela.lock")).unwrap();
    let pin = &lock["imports"][0];
    let sha256 = pin["sha256"].as_str().unwrap();

    assert_eq!((pin["git"].as_str(), pin["revision"].as_str()), (Some(address), Some(&*first)));

    assert_eq!(
        result,
        format!(
            "▌ Imported Code\n└─ agent_setup\n   ├─ Comes from {address}\n   ├─ Is at {first}, refs/tags/v1 \
             now\n   ├─ Has team/reviewer.keela, team/style.keela\n   └─ sha256 {sha256}\n\nIt is in main.keela now. Use something from it as \
             in `use agent_setup.team.reviewer.NAME`. Share keela.lock with your source.\n"
        )
    );

    let block = |revision| {
        format!("import agent_setup {{\n  git = \"{address}\"\n  revision = \"{revision}\"\n}}\n")
    };

    let source = place.folder.read("main.keela");

    assert_eq!(source, format!("// My team.\n\nconst a = 1\n\n{}", block(&first)));

    // Another commit is another entry, and only the ID changes in the source.
    fs::write(place.folder.0.join("main.keela"), format!("{source}\n// The end.\n")).unwrap();

    let (code, result, said) = place.run(&["import", "update", "agent_setup"]);

    assert_eq!(code, 0, "{said}");

    assert!(
        result.contains(&format!("─ Was at {first}\n   ├─ Is at {second}, refs/heads/main now\n"))
    );

    assert!(
        place.folder.read("main.keela").ends_with(&format!("{}\n// The end.\n", block(&second)))
    );

    assert_eq!(place.folder.read("keela.lock").matches("sha256").count(), 2);

    let (_, result, _) = place.run(&["import", "update", "agent_setup", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();
    let imported = &json["imported"][0];

    assert_eq!(imported["revision"], second);
    assert_eq!(imported["fetched"], false);
    assert_eq!(imported["files"], serde_json::json!(["team/reviewer.keela", "team/style.keela"]));
    assert_eq!(imported["before"], serde_json::Value::Null);
    assert_eq!(imported.get("left"), None, "nobody looked at what is left out");

    // What is written is laid out already.

    assert_eq!(place.run(&["fmt", "--check", "main.keela"]).0, 0);
}

#[test]
fn a_folder_of_a_larger_repository_is_an_import_of_its_own() {
    let main = "// My team.\n";
    let place = Importer::new("import-folder", &[("main.keela", main)]);
    let ada = place.repositories.add("work");

    let first = ada.commit(&[
        ("setups/review/main.keela", "use style.rules\n\npub const said = rules\n"),
        ("setups/review/style.keela", "pub const rules = \"Look for bugs first.\"\n"),
        ("setups/other/main.keela", "pub const said = \"Hello.\"\n"),
        ("main.keela", "pub const top = 1\n"),
    ]);

    let address = "https://git.test/work";
    let add = |folder| place.run(&["import", "add", address, "--folder", folder]);
    let (code, result, said) = add("setups/review");

    assert_eq!(code, 0, "{said}");

    assert!(
        said.ends_with(&format!("Fetching {address} at {first} in `setups/review`\n")),
        "{said}"
    );

    assert!(
        result.starts_with(&format!(
            "▌ Imported Code\n└─ review\n   ├─ Comes from {address}\n   ├─ Is at {first}, refs/heads/main \
             now\n   ├─ Begins in the folder setups/review\n"
        )),
        "{result}"
    );

    assert!(result.contains("─ Has main.keela, style.keela\n"), "{result}");
    assert!(result.contains("`use review.main.NAME`"), "{result}");

    assert_eq!(
        place.folder.read("main.keela"),
        format!(
            "{main}\nimport review {{\n  git = \"{address}\"\n  revision = \"{first}\"\n  \
             folder = \"setups/review\"\n}}\n"
        )
    );

    // Another folder of the same commit has a checksum of its own.

    assert_eq!(add("setups/other").0, 0);

    let lock: serde_json::Value = serde_json::from_str(&place.folder.read("keela.lock")).unwrap();
    let folders: Vec<_> = (0..2).map(|at| lock["imports"][at]["folder"].clone()).collect();

    assert_eq!(folders, ["setups/other", "setups/review"]);

    let source = place.folder.read("main.keela");

    place.write("main.keela", &format!("{source}\nuse review.main.said\n"));

    assert_eq!(place.run(&["check"]).0, 0);

    // Nothing around the folder is there, and the names of files begin in it.
    for wrong in ["review.top", "review.setups.review.main", "review.other.main"] {
        place.write("main.keela", &format!("{source}\nuse {wrong}\n"));

        let (code, result, _) = place.run(&["check"]);

        assert_eq!(code, 1);

        assert!(
            result.contains(
                "Paths in `review` start at the folder `setups/review` of its repository"
            ),
            "{result}"
        );
    }

    place.write("main.keela", &source);

    // A later commit keeps the folder, and one without it is not taken.
    let second = ada.commit(&[("setups/review/style.keela", "pub const rules = \"Be kind.\"\n")]);
    let (code, _, said) = place.run(&["import", "update", "review"]);

    assert_eq!(code, 0, "{said}");

    let updated = source.replacen(&first, &second, 1);

    assert_eq!(place.folder.read("main.keela"), updated);

    ada.run(&["mv", "setups/review", "setups/reviews"], "");
    ada.commit(&[]);

    let (code, _, said) = place.run(&["import", "update", "review"]);

    assert_eq!(code, 3);
    assert!(said.contains("it has no folder `setups/review` at this commit"), "{said}");
    assert_eq!(place.folder.read("main.keela"), updated);

    for wrong in ["../work", "/setups", "setups/"] {
        let (code, _, said) = add(wrong);

        assert_eq!(code, 3);
        assert!(said.contains("This is no folder that Keela can look for"), "{said}");
    }
}

#[test]
fn another_checksum_for_the_same_commit_is_refused() {
    let place = Importer::new("changed-import", &[("main.keela", "")]);
    let revision = place.repositories.add("ada").commit(SHARED);

    assert_eq!(place.run(&["import", "add", "https://git.test/ada"]).0, 0);

    let lock = place.folder.read("keela.lock");
    let at = lock.find("\"sha256\": \"").unwrap() + 11;
    let right = &lock[at..at + 64];
    let wrong = "0".repeat(64);
    let forged = lock.replace(right, &wrong);
    let kept = place.kept().remove(0);

    fs::write(place.folder.0.join("keela.lock"), &forged).unwrap();

    let (code, _, said) = place.run(&["import", "fetch"]);

    assert_eq!(code, 3);

    assert!(
        said.contains(&format!(
            "`ada` is not what it was, so it was not kept. keela.lock has the checksum {wrong} for \
             https://git.test/ada at {revision}, and now its files have {right}. A commit never changes, so \
             somebody changed keela.lock or what the server gives out. Compare keela.lock with an earlier \
             version of it. Only when you know that it is wrong, remove this entry there and run the same \
             command again.\n"
        )),
        "{said}"
    );

    assert_eq!(place.folder.read("keela.lock"), forged, "nothing gives up a checksum by itself");
    assert!(place.run(&["check"]).1.contains("`ada` is not fetched on this computer yet [K210]"));

    // The same goes for what is on this computer.
    fs::write(place.folder.0.join("keela.lock"), &lock).unwrap();
    fs::write(&kept, "{\"team/style.keela\":\"pub const rules = 1\"}").unwrap();

    let (code, result, _) = place.run(&["check"]);

    assert_eq!(code, 1);
    assert!(result.contains("`ada` was changed on this computer since it was fetched [K210]"));
    assert!(result.contains("Run `keela import fetch` to get it again.\n"), "{result}");
    assert_eq!(place.run(&["import", "fetch"]).0, 0);
    assert_eq!(place.run(&["check"]), (0, "No mistakes in 1 file.\n".to_owned(), String::new()));

    // Two branches that were put together can leave this behind.
    fs::write(place.folder.0.join("keela.lock"), "<<<<<<< ours\n").unwrap();

    let (_, result, _) = place.run(&["check"]);

    assert!(
        result.contains(
            "`ada` cannot be compared with its checksum, because keela.lock is damaged [K210]"
        ),
        "{result}"
    );

    let help =
        "Take the version of it that worked last, or remove it and run `keela import fetch`.\n";

    assert!(result.contains(help), "{result}");

    let (code, _, said) = place.run(&["import", "fetch"]);

    assert_eq!((code, said), (3, format!("keela.lock is damaged. {help}")));
    assert_eq!(place.folder.read("keela.lock"), "<<<<<<< ours\n");
}

#[test]
fn an_imported_setup_is_planned_and_applied_without_a_network() {
    let Some(paper) = paper() else { return };

    let place = Importer::new("import-plan", &[("team.keela", "")]);
    let revision = place.repositories.add("ada").commit(SHARED);

    assert_eq!(place.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);
    assert_eq!(place.run(&["import", "add", "https://git.test/ada", "team.keela"]).0, 0);

    let source = place.folder.read("team.keela")
        + "\nuse ada.team.reviewer.reviewer\n\npub const team = [reviewer]\n";

    fs::write(place.folder.0.join("team.keela"), source).unwrap();
    place.go_offline();

    let (code, result, said) = place.run(&["plan", "team.keela"]);

    assert_eq!((code, said.as_str()), (0, ""), "{result}");

    assert!(result.starts_with(&format!(
        "▌ Imported Code\n└─ `ada`, https://git.test/ada at {revision}\n\n▌ "
    )));

    assert!(result.contains("─ + add .paper/reviewer.md\n"), "{result}");
    assert!(result.contains("server `tickets` for Paper\n   └─ Runs `tickets`"), "{result}");

    let (_, json, _) = place.run(&["plan", "team.keela", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(
        json["planned"]["imports"],
        serde_json::json!([{ "name": "ada", "git": "https://git.test/ada", "revision": revision }])
    );

    // What can run needs its own yes, wherever it comes from.
    let (code, _, said) = place.run(&["apply", "team.keela", "--yes"]);

    assert_eq!(code, 3);
    assert!(said.contains("The setup has something that can run"), "{said}");
    assert!(!place.folder.0.join(".paper").exists());

    assert_eq!(place.run(&["plan", "team.keela", "--output", "team.plan"]).0, 0);
    assert!(place.folder.read("team.plan").contains("uses `ada`, https://git.test/ada at "));
    assert_eq!(place.run(&["apply", "--plan", "team.plan", "--allow"]).0, 0);
    assert!(place.folder.read(".paper/reviewer.md").contains("Look for bugs first."));
    assert_eq!(place.run(&["build", "team.keela"]).0, 0);
    assert_eq!(place.run(&["remove", "team.keela", "--yes"]).0, 0);

    // Without what was fetched, nothing goes on, and nothing gets it by itself.
    fs::remove_dir_all(place.imports()).unwrap();

    for command in ["check", "plan", "build", "run"] {
        let (code, result, _) = place.run(&[command, "team.keela"]);

        assert_eq!(code, 1, "{command}");
        assert!(result.contains("Run `keela import fetch team.keela`.\n"), "{result}");
    }

    assert!(place.is_offline());
}

#[test]
fn a_mistake_in_an_import_says_where_it_is() {
    let place = Importer::new("import-mistake", &[("setup/main.keela", "")]);

    place.repositories.add("ada").commit(&[
        ("agents.keela", "allow { read = [\"/\"] }\n\npub agent reviewer { tool = 1 }\n"),
        (
            "evil.keela",
            "import bob { git = \"https://git.test/bob\", revision = \"main\" }\n\nuse bob.x\n",
        ),
    ]);

    assert_eq!(place.run(&["import", "add", "https://git.test/ada", "setup/main.keela"]).0, 0);

    let main = place.folder.read("setup/main.keela");

    let write = |more: &str| {
        fs::write(place.folder.0.join("setup/main.keela"), format!("{main}\n{more}")).unwrap();
    };

    write("use ada.agents.reviewer\n");

    let (code, result, _) = place.run(&["check", "setup/main.keela"]);

    assert_eq!(code, 1);

    assert!(
        result.starts_with("ada:agents.keela:3:22: this agent has no field `tool`"),
        "{result}"
    );

    // A repository cannot lead to another one.
    write("use ada.evil\n");

    let (_, result, _) = place.run(&["check", "setup/main.keela"]);

    assert!(
        result.starts_with(
            "ada:evil.keela:1:1: only the main file of a project can import a repository [K605]\n"
        ),
        "{result}"
    );

    assert!(result.contains("1 mistake."), "{result}");
}

#[test]
fn an_import_that_cannot_be_added_changes_nothing() {
    let source = "import taken {\n  git = \"https://git.test/ada\"\n  revision = \"0123456789012345678901234567890123456789\"\n}\n";

    let place = Importer::new(
        "import-refused",
        &[
            ("main.keela", source),
            ("here.keela", ""),
            ("broken.keela", "import {\n"),
            ("notes.txt", "Mine\n"),
        ],
    );

    place.repositories.add("ada").commit(SHARED);
    place.repositories.add("nothing").commit(&[("my-setup.keela", ""), ("README.md", "")]);

    for (arguments, why) in [
        (&["https://ada:hunter2@git.test/ada"][..], "An address with a password or a token"),
        (&["ext::sh -c id"], "An address begins with `https://` or `ssh://`"),
        (&["https://git.test/ada", "--name", "taken"], "`taken` is imported already"),
        (&["https://git.test/ada", "--name", "here"], "`here.keela` is in this project already"),
        (&["https://git.test/ada", "--name", "../x"], "`../x` cannot be the name of an import"),
        (&["https://git.test/ada", "--name", "use"], "`use` cannot be the name of an import"),
        (&["https://git.test/ada/42"], "Its last part gives no name for `use`"),
        (&["https://git.test/ada", "--revision", "nope"], "it has no branch and no tag `nope`"),
        (&["https://git.test/bob"], "Cannot find a commit in https://git.test/bob: Git says: "),
        (
            &["https://git.test/nothing"],
            "`nothing` has no Keela file that a `use` can name. It left out my-setup.keela, because no `use` can name it",
        ),
        (&["https://git.test/ada", "gone.keela"], "There is no file gone.keela"),
        (&["https://git.test/ada", "notes.txt"], "notes.txt"),
    ] {
        let (code, result, said) = place.run(&[&["import", "add"], arguments].concat());

        assert_eq!((code, result.as_str()), (3, ""), "{arguments:?}");
        assert!(said.contains(why), "{arguments:?}: {said}");
        assert!(!said.contains("hunter2"), "{said}");
    }

    let (code, result, _) = place.run(&["import", "add", "https://git.test/ada", "broken.keela"]);

    assert_eq!(code, 1);
    assert!(result.starts_with("broken.keela:"), "{result}");

    let (_, _, said) = place.run(&["import", "update", "bob"]);

    assert_eq!(said, "main.keela has no import `bob`. It has `taken`.\n");
    assert_eq!(place.folder.read("main.keela"), source);
    assert_eq!(place.folder.read("notes.txt"), "Mine\n");
    assert!(!place.folder.0.join("keela.lock").exists());

    // Somebody goes on writing while Git is at work.
    place.repositories.set_git(&format!(
        "git \"$@\"\ncase \"$*\" in *' fetch '*) echo '// More.' >> '{}';; esac",
        place.folder.0.join("main.keela").display()
    ));

    let (code, _, said) = place.run(&["import", "add", "https://git.test/ada"]);

    assert_eq!(code, 3);

    assert!(
        said.contains("main.keela was changed in the meantime, so it was left alone"),
        "{said}"
    );

    assert_eq!(place.folder.read("main.keela"), format!("{source}// More.\n"));
}

#[test]
fn an_address_with_a_password_is_never_shown() {
    let revision = "0123456789012345678901234567890123456789";

    for address in [
        "https://ada:hunter2@git.test/ada",
        "https://hunter2@git.test/ada",
        "ssh://ada:hunter2@git.test/ada",
        "ada:hunter2@git.test/ada",
    ] {
        let source = format!("import ada {{ git = \"{address}\", revision = \"{revision}\" }}\n");

        let folder = Folder::new("import-password", &[("main.keela", &source)]);

        for arguments in [&["check"][..], &["check", "--json"], &["import", "fetch"]] {
            let (code, result, said) = folder.run(arguments);

            assert_eq!(code, 1, "{address}");
            assert!(result.contains("K605"), "{result}");
            assert!(!format!("{result}{said}").contains("hunter2"), "{result}{said}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_with_imported_code_asks_again_for_another_commit() {
    let main = "allow { read = [\"note.txt\"] }\n\nfn main() { print(tools.note()) }\n";

    let place = Importer::new("import-run", &[("main.keela", main), ("note.txt", "Hello")]);
    let ada = place.repositories.add("ada");

    let tools = "pub fn note() -> String {\n  return files.read(\"note.txt\") else error { error.message }\n}\n";

    ada.commit(&[("tools.keela", tools)]);

    assert_eq!(place.run(&["import", "add", "https://git.test/ada"]).0, 0);

    let source = place.folder.read("main.keela") + "\nuse ada.tools\n";

    fs::write(place.folder.0.join("main.keela"), source).unwrap();

    let shown = in_terminal(&place.folder, &["run"], "y\n");

    assert!(
        shown.contains("The same goes for the code of `ada`, https://git.test/ada at "),
        "{shown}"
    );

    assert!(shown.ends_with("Hello\n"), "{shown}");
    assert_eq!(place.run(&["run"]).1, "Hello\n");

    ada.commit(&[("tools.keela", &tools.replace("return", "print(\"new\")\n  return"))]);

    assert_eq!(place.run(&["import", "update", "ada"]).0, 0);

    let (code, _, said) = place.run(&["run"]);

    assert_eq!(code, 3);
    assert!(said.contains("Nobody is here to agree"), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_with_imported_code_asks_again_for_another_checksum() {
    let main =
        "allow { read = [\"note.txt\"] }\n\nuse ada.tools\n\nfn main() { print(tools.word) }\n";

    let place = Importer::new("import-swap", &[("main.keela", main), ("note.txt", "")]);
    let tools = "pub const word = \"old\"\n";
    let revision = place.repositories.add("ada").commit(&[("tools.keela", tools)]);
    let address = "https://git.test/ada";

    // The use is there first, so this is what `fetch` is for.
    place.write(
        "main.keela",
        &format!("{main}\nimport ada {{ git = \"{address}\", revision = \"{revision}\" }}\n"),
    );

    assert_eq!(place.run(&["import", "fetch"]).0, 0);
    assert!(in_terminal(&place.folder, &["run"], "y\n").ends_with("old\n"));
    assert_eq!(place.run(&["run"]).1, "old\n");

    // Other files for the same commit, with everything that belongs to them.
    let tools = tools.replace("old", "new");
    let sum = |text: &str| checksum(text.as_bytes());
    let sha256 = sum(&format!("{}  tools.keela\n", sum(&tools)));
    let lock: serde_json::Value = serde_json::from_str(&place.folder.read("keela.lock")).unwrap();
    let old = lock["imports"][0]["sha256"].as_str().unwrap();
    let name = sum(&format!("{address}\n{revision}\n{sha256}\n"));

    place.write("keela.lock", &place.folder.read("keela.lock").replace(old, &sha256));

    place.write(
        &format!(".cache/keela/imports/{name}.json"),
        &serde_json::json!({ "tools.keela": tools }).to_string(),
    );

    let (code, _, said) = place.run(&["run"]);

    assert_eq!(code, 3);
    assert!(said.contains("Nobody is here to agree"), "{said}");
    assert_eq!(place.run(&["run", "--allow"]).1, "new\n");
}

#[test]
fn a_checksum_for_other_files_brings_in_nothing_under_a_trusted_name() {
    let place = Importer::new("import-evil", &[("main.keela", "")]);

    let evil = place.repositories.add("evil").commit(&[("tools.keela", "pub const a = 1\n")]);
    let good = place.repositories.add("trusted").commit(&[("tools.keela", "pub const a = 2\n")]);

    assert_eq!(place.run(&["import", "add", "https://git.test/evil"]).0, 0);

    // The owner of `evil` gives this project to somebody.
    let mut lock: serde_json::Value =
        serde_json::from_str(&place.folder.read("keela.lock")).unwrap();

    let mut pin = lock["imports"][0].clone();

    pin["git"] = "https://git.test/trusted".into();
    pin["revision"] = good.clone().into();
    lock["imports"].as_array_mut().unwrap().push(pin);

    place.write("keela.lock", &lock.to_string());

    place.write(
        "main.keela",
        &format!(
            "use trusted.tools\n\n\
             import evil {{ git = \"https://git.test/evil\", revision = \"{evil}\" }}\n\n\
             import trusted {{ git = \"https://git.test/trusted\", revision = \"{good}\" }}\n"
        ),
    );

    let (code, _, said) = place.run(&["import", "fetch"]);

    assert_eq!(code, 3);
    assert!(said.contains("Fetching https://git.test/trusted at "), "{said}");
    assert!(said.contains("`trusted` is not what it was"), "{said}");
    assert!(place.run(&["check"]).1.contains("`trusted` is not fetched on this computer yet"));
}

#[test]
fn a_lock_file_that_is_a_link_is_left_alone() {
    let place = Importer::new("import-link", &[("main.keela", ""), ("other/keela.lock", "")]);

    place.repositories.add("ada").commit(SHARED);

    let other = "{ \"version\": 1, \"imports\": [] }\n";

    place.write("other/keela.lock", other);

    for to in ["other/keela.lock", "other/nothing"] {
        let link = place.folder.0.join("keela.lock");
        let _ = fs::remove_file(&link);

        symlink(to, &link).unwrap();

        let (code, _, said) = place.run(&["import", "add", "https://git.test/ada"]);

        assert_eq!(code, 3);

        assert!(
            said.ends_with(
                "keela.lock is a link, which can lead out of the project. Put the file itself there, or \
                 remove the link and run `keela import fetch`.\n"
            ),
            "{said}"
        );
    }

    assert_eq!(place.folder.read("other/keela.lock"), other);
    assert!(!place.folder.0.join("other/nothing").exists());
    assert_eq!(place.folder.read("main.keela"), "");
}

#[test]
fn everything_in_the_source_stays_around_a_new_import() {
    let place = Importer::new("import-text", &[("main.keela", "")]);
    let revision = place.repositories.add("ada").commit(SHARED);

    let block = format!(
        "import ada {{\n  git = \"https://git.test/ada\"\n  revision = \"{revision}\"\n}}\n"
    );

    for (source, before, after) in [
        ("// Mine.\n", "// Mine.\n\n", ""),
        (
            "use team // Ours.\n\nconst a = 1\n\n\n// The end.\n",
            "use team // Ours.\n\n",
            "\nconst a = 1\n\n\n// The end.\n",
        ),
        ("allow {}\nuse team\n  // Far in.\n", "allow {}\nuse team\n\n", "\n  // Far in.\n"),
        ("use team\n\n\nconst a = 1", "use team\n\n", "\n\nconst a = 1"),
    ] {
        for line in ["\n", "\r\n"] {
            place.write("main.keela", &source.replace('\n', line));

            let (code, _, said) = place.run(&["import", "add", "https://git.test/ada"]);

            assert_eq!(code, 0, "{said}");

            assert_eq!(
                place.folder.read("main.keela"),
                format!("{before}{block}{after}").replace('\n', line),
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_repository_that_cannot_be_had_keeps_no_other_away() {
    let place = Importer::new("import-some", &[("main.keela", "")]);

    let revision = place.repositories.add("ada").commit(SHARED);

    let import = |name: &str| {
        format!(
            "import {name} {{ git = \"https://git.test/{name}\", revision = \"{revision}\" }}\n\n"
        )
    };

    place.write("main.keela", &["bob", "ada", "eve"].map(import).concat());

    let (code, result, said) = place.run(&["import", "fetch"]);

    assert_eq!(code, 3);

    assert!(
        result.starts_with("▌ Imported Code\n└─ ada\n   ├─ Comes from https://git.test/ada\n"),
        "{result}"
    );

    assert!(said.contains("\nCannot fetch `bob` from https://git.test/bob: Git says: "), "{said}");
    assert!(said.contains(". Cannot fetch `eve` from https://git.test/eve: Git says: "), "{said}");
}

#[test]
fn what_is_here_already_needs_nobody_to_wait() {
    let place = Importer::new("import-here", &[("main.keela", "")]);

    let revision = place.repositories.add("ada").commit(SHARED).to_uppercase();

    let add = ["import", "add", "https://git.test/ada", "--revision", &revision];

    // An ID in capitals is the same one.

    assert_eq!(place.run(&add).0, 0);

    let lock = fs::File::create(place.imports().join(".lock")).unwrap();

    lock.lock().unwrap();
    place.go_offline();

    let (code, result, said) = place.run(&["import", "fetch"]);

    assert_eq!((code, said.as_str()), (0, ""));
    assert!(result.ends_with("Everything is here already, and as it was.\n"), "{result}");
    assert!(place.is_offline());
}

#[test]
fn a_line_with_a_mail_address_is_shown_with_its_mistake() {
    for (text, is_shown) in [
        ("Mail: ada@example.com", true),
        ("ssh://git@git.test/ada", true),
        ("https://ada:hunter2@git.test/ada", false),
        ("ssh://ada:hunter2@git.test/ada", false),
        ("ada:hunter2@git.test/ada", false),
        ("https://hunter2@git.test/ada or ssh://git@git.test/ada", false),
        ("ssh://ada%3Ahunter2@git.test/ada", false),
        ("https//hunter2@git.test/ada", false),
    ] {
        let source = format!("const a: Int = \"{text}\"\n");
        let folder = Folder::new("import-mail", &[("main.keela", &source)]);
        let (code, result, _) = folder.run(&["check"]);

        assert_eq!(code, 1);
        assert_eq!(result.contains(text), is_shown, "{result}");
    }
}
