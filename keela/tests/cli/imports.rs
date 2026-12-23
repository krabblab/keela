//! Importing repositories on the command line, as the person who does it sees it.

use std::fs;

#[path = "../../../keela-host/tests/repository/mod.rs"]
mod repository;

use repository::Repositories;

use super::{Folder, paper};

#[cfg(target_os = "linux")]
use super::in_terminal;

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

    /// From here on, nothing may call Git.
    fn go_offline(&self) {
        self.repositories.set_git(&format!("touch '{}'", self.folder.0.join("called").display()));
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
            "agent_setup  {address}\n  revision {first}  (refs/tags/v1 now)\n  sha256   {sha256}\n  \
             has team/reviewer.keela, team/style.keela\nIt is in main.keela now. Use something from it as \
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
        result
            .contains(&format!("  before   {first}\n  revision {second}  (refs/heads/main now)\n"))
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

    // What is written is laid out already.

    assert_eq!(place.run(&["fmt", "--check", "main.keela"]).0, 0);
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
    let kept = place.folder.0.join(format!(".cache/keela/imports/{right}.json"));

    assert!(kept.exists(), "{}", kept.display());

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

    assert!(result.contains("`ada` cannot be compared with its checksum [K210]"), "{result}");
    assert!(result.contains("keela.lock is damaged."), "{result}");
    assert_eq!(place.run(&["import", "fetch"]).0, 3);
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
    assert!(result.starts_with(&format!("Uses `ada`, https://git.test/ada at {revision}\nIn ")));
    assert!(result.contains("add     .paper/reviewer.md  for paper"), "{result}");
    assert!(result.contains("server tickets: runs `tickets`"), "{result}");

    let (_, json, _) = place.run(&["plan", "team.keela", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(
        json["planned"]["imports"],
        serde_json::json!([{ "name": "ada", "git": "https://git.test/ada", "revision": revision }])
    );

    // What can run needs its own yes, wherever it comes from.
    let (code, _, said) = place.run(&["apply", "team.keela", "--yes"]);

    assert_eq!(code, 3);
    assert!(said.contains("the setup has something that can run"), "{said}");
    assert!(!place.folder.0.join(".paper").exists());

    assert_eq!(place.run(&["plan", "team.keela", "--output", "team.plan"]).0, 0);
    assert!(place.folder.read("team.plan").contains("uses `ada`, https://git.test/ada at "));
    assert_eq!(place.run(&["apply", "--plan", "team.plan", "--allow"]).0, 0);
    assert!(place.folder.read(".paper/reviewer.md").contains("Look for bugs first."));
    assert_eq!(place.run(&["build", "team.keela"]).0, 0);
    assert_eq!(place.run(&["remove", "team.keela", "--yes"]).0, 0);

    // Without what was fetched, nothing goes on, and nothing gets it by itself.
    fs::remove_dir_all(place.folder.0.join(".cache/keela/imports")).unwrap();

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
        &[("main.keela", source), ("here.keela", ""), ("broken.keela", "import {\n")],
    );

    place.repositories.add("ada").commit(SHARED);
    place.repositories.add("nothing").commit(&[("my-setup.keela", ""), ("README.md", "")]);

    for (arguments, why) in [
        (&["https://ada:hunter2@git.test/ada"][..], "an address with a password or a token"),
        (&["ext::sh -c id"], "an address begins with `https://` or `ssh://`"),
        (&["https://git.test/ada", "--name", "taken"], "`taken` is imported already"),
        (&["https://git.test/ada", "--name", "here"], "`here.keela` is in this project already"),
        (&["https://git.test/ada", "--name", "../x"], "`../x` cannot be the name of an import"),
        (&["https://git.test/ada", "--name", "use"], "`use` cannot be the name of an import"),
        (&["https://git.test/ada/42"], "the address gives no name for `use`"),
        (&["https://git.test/ada", "--revision", "nope"], "it has no branch and no tag `nope`"),
        (&["https://git.test/bob"], "cannot find a commit in https://git.test/bob: Git says: "),
        (
            &["https://git.test/nothing"],
            "`nothing` has no Keela file that a `use` can name. It left out my-setup.keela, because no `use` can name it",
        ),
        (&["https://git.test/ada", "gone.keela"], "there is no file gone.keela"),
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
