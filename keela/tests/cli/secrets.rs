//! Secrets from a password manager, whose tool is made up here.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::{Folder, TEAM, paper};

struct Place(Folder);

const PLACE: &str = "op://Work/Tickets 2/token";

impl Place {
    /// A project that needs `TICKETS_TOKEN`, and a tool that writes down how somebody calls it.
    fn new(name: &str, tool: &str, script: &str) -> Self {
        let place =
            Self(Folder::new(name, &[("main.keela", TEAM), ("bin/none", ""), (".cache/none", "")]));

        place.tool(tool, script);
        place
    }

    fn tool(&self, tool: &str, script: &str) {
        let path = self.0.0.join("bin").join(tool);
        let log = self.0.0.join("log");
        let new = path.with_extension("new");

        fs::write(
            &new,
            format!("#!/bin/sh\necho \"$0|$PWD|$*\" >> '{}'\n{script}\n", log.display()),
        )
        .unwrap();

        fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).unwrap();

        // Another test can hold a file for a moment that is written here, and then nobody can run it.
        let status = std::process::Command::new("cp").arg("-p").args([&new, &path]).status();

        assert!(status.unwrap().success());
    }

    fn run_with(&self, arguments: &[&str], variables: &[(&str, &str)]) -> (i32, String, String) {
        let path = std::env::var("PATH").unwrap();

        let output = self
            .0
            .command(arguments)
            .env("PATH", format!("{}:{path}", self.0.0.join("bin").display()))
            .env("PASSWORD_STORE_DIR", self.0.0.join("store"))
            .envs(variables.iter().copied())
            .output()
            .unwrap();

        let text = |bytes| String::from_utf8(bytes).unwrap();

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        self.run_with(arguments, &[])
    }

    /// How the tool was called since the last time, without the path of the tool. It always runs in the home.
    fn calls(&self) -> Vec<String> {
        let log = self.0.0.join("log");
        let text = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(&log);

        let home = self.0.0.join(".cache").canonicalize().unwrap();

        let call = |line: &str| {
            let [_, folder, words] = line.split('|').collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };

            assert_eq!(Path::new(folder).canonicalize().unwrap(), home, "{line}");

            words.to_owned()
        };

        text.lines().map(call).collect()
    }

    /// Every file that Keela keeps for its user, one after the other.
    fn kept(&self) -> String {
        let mut folders = vec![self.0.0.join(".cache")];
        let mut text = String::new();

        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();

                if path.is_dir() {
                    folders.push(path);
                } else {
                    text.push_str(&String::from_utf8_lossy(&fs::read(path).unwrap()));
                }
            }
        }

        text
    }
}

#[test]
fn a_secret_comes_from_a_password_manager_and_stays_nowhere_else() {
    let Some(paper) = paper() else { return };

    let place = Place::new("secret-op", "op", "printf hunter2");

    assert_eq!(place.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (_, before, _) = place.run(&["plan"]);

    assert!(
        before.contains(
            "Missing the value of `TICKETS_TOKEN`. An environment variable with the same name has to have it, \
             or `keela secret add` says where it is in a password manager.\n"
        ),
        "{before}"
    );

    let (code, added, said) = place.run(&["secret", "add", "TICKETS_TOKEN", PLACE]);

    assert_eq!((code, said.as_str()), (0, ""), "{added}");

    assert!(
        added.starts_with(&format!(
            "▌ Secrets\n└─ TICKETS_TOKEN\n   └─ {PLACE}\n\nIt has a value there. "
        )),
        "{added}"
    );

    assert_eq!(place.calls(), [format!("read --no-newline {PLACE}")]);

    // One question for a whole plan, however many parts need it.
    let (code, planned, said) = place.run(&["plan", "--output", "team.plan"]);

    assert_eq!((code, said.as_str()), (0, ""), "{planned}");
    assert!(!planned.contains("Missing"), "{planned}");
    assert_eq!(place.calls().len(), 1);

    let (_, json, _) = place.run(&["plan", "--json"]);
    let (code, applied, said) = place.run(&["apply", "--plan", "team.plan", "--allow"]);

    assert_eq!(code, 0, "{said}");
    assert!(place.0.read(".paper/settings.json").contains("hunter2"));

    let shown = [added, planned, json, applied, said, place.0.read("team.plan"), place.kept()];

    assert!(shown.iter().all(|text| !text.contains("hunter2")), "{shown:?}");

    // A variable is for one command, so it comes first, and nobody is asked for a fingerprint.
    place.calls();

    let (_, planned, _) = place.run_with(&["plan"], &[("TICKETS_TOKEN", "other")]);

    assert!(planned.contains("gets `TICKETS_TOKEN`"), "{planned}");
    assert_eq!(place.calls(), [""; 0]);

    // An empty one is as good as none.

    assert_eq!(place.run_with(&["plan", "--check"], &[("TICKETS_TOKEN", "")]).0, 0);
    assert_eq!(place.calls().len(), 1);

    assert_eq!(
        place.run(&["secret", "list"]).1,
        format!("▌ Secrets\n└─ TICKETS_TOKEN\n   └─ {PLACE}\n")
    );

    let (code, removed, _) = place.run(&["secret", "remove", "TICKETS_TOKEN"]);

    assert_eq!(code, 0);
    assert!(removed.contains("It is still there."), "{removed}");
    assert!(place.run(&["secret", "list"]).1.starts_with("No secret comes from"));
    assert_eq!(place.calls(), [""; 0], "none of these needs the vault");
    assert_eq!(place.run(&["secret", "remove", "TICKETS_TOKEN"]).0, 3);
}

#[test]
fn a_vault_that_gives_nothing_says_why_and_changes_nothing() {
    let Some(paper) = paper() else { return };

    let place = Place::new("secret-locked", "op", "printf hunter2");

    assert_eq!(place.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);
    assert_eq!(place.run(&["secret", "add", "TICKETS_TOKEN", PLACE]).0, 0);

    for (script, why) in [
        (
            "echo '[ERROR] you are not signed in.' >&2; exit 1",
            "1Password says: [ERROR] you are not signed in.",
        ),
        (
            "printf hunter2; echo 'no hunter2 here' >&2; exit 1",
            "1Password says: nothing that can be shown.",
        ),
        ("printf '\\033[2J' >&2; exit 1", "1Password says: \u{fffd}[2J."),
        (
            "echo '(node:1) Warning: old.' >&2; echo 'Vault is locked.' >&2; exit 1",
            "1Password says: Vault is locked.",
        ),
        (
            "echo 'gpg: old'; printf 'gpg: a\\ngpg: no terminal\\ngpg: failed\\n' >&2; exit 1",
            "1Password says: gpg: no terminal gpg: failed.",
        ),
        ("exit 0", "what 1Password has there is empty."),
        ("printf '\\377'", "what 1Password has is no text."),
    ] {
        place.tool("op", script);

        let (code, planned, _) = place.run(&["plan"]);

        // The rest of the plan is there to read.

        assert_eq!(code, 0);
        assert!(planned.contains(".paper/reviewer.md"), "{planned}");

        assert!(
            planned.contains(&format!("Missing the value of `TICKETS_TOKEN`: {why}\n")),
            "{planned}"
        );

        let (_, json, _) = place.run(&["plan", "--json"]);
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(json["planned"]["missing"], serde_json::json!(["TICKETS_TOKEN"]));
        assert_eq!(json["planned"]["unread"][0]["what"], "TICKETS_TOKEN");

        let (code, applied, said) = place.run(&["apply", "--yes", "--allow"]);

        assert_eq!(code, 3);
        assert!(said.contains("A secret has no value here, so nothing was changed"), "{said}");
        assert!(!place.0.0.join(".paper").exists());
        assert!(!format!("{planned}{json}{applied}{said}").contains("hunter2"));
    }

    fs::remove_file(place.0.0.join("bin/op")).unwrap();

    let (_, planned, _) = place.run(&["plan"]);

    assert!(
        planned.contains("1Password has the value, and its tool `op` is not here"),
        "{planned}"
    );

    // Nobody knows any more where a value is, or whether somebody else wrote that down.
    let kept = place.0.0.join(".cache").join(if cfg!(target_os = "macos") {
        "Library/Application Support/keela"
    } else {
        "keela"
    });

    fs::write(kept.join("secrets.json"), "{").unwrap();

    let (_, planned, _) = place.run(&["plan"]);

    assert!(planned.contains("secrets.json is damaged"), "{planned}");

    fs::write(kept.join("secrets.json"), r#"{"version":2,"vaults":[]}"#).unwrap();

    let (_, _, said) = place.run(&["secret", "list"]);

    assert!(said.contains("comes from a later Keela. Update Keela"), "{said}");

    fs::set_permissions(&kept, fs::Permissions::from_mode(0o777)).unwrap();

    let (code, _, said) = place.run(&["secret", "list"]);

    assert_eq!(code, 3);
    assert!(said.contains("is not closed to other people"), "{said}");
}

#[test]
fn each_tool_is_called_as_its_maker_says() {
    let id = "7ac9cae8-5067-4faf-b6ab-acfd00e2c328";
    let place = Place::new("secret-tools", "bw", "echo hunter2");

    place.tool("pass", "printf 'hunter2\\nuser: ada\\n'");
    fs::create_dir_all(place.0.0.join("store/work")).unwrap();

    for (address, call) in [
        (format!("bitwarden://{id}"), format!("--nointeraction --raw get password {id}")),
        ("pass://work/tickets".to_owned(), "show work/tickets".to_owned()),
    ] {
        let (code, _, said) = place.run(&["secret", "add", "A", &address]);

        assert_eq!(code, 0, "{said}");
        assert_eq!(place.calls(), [call]);
    }

    // It would print what is in the folder, and end as if all were well.
    let (code, _, said) = place.run(&["secret", "add", "A", "pass://work"]);

    assert_eq!(code, 3);
    assert!(said.contains("Pass has a folder there, and no secret"), "{said}");

    // For pass, an empty variable is none, and then its store is in the home.
    let home = place.0.0.join("home");
    let home = home.to_str().unwrap();

    fs::create_dir_all(place.0.0.join("home/.password-store/mail")).unwrap();

    let (code, _, said) = place.run_with(
        &["secret", "add", "A", "pass://mail"],
        &[("PASSWORD_STORE_DIR", ""), ("HOME", home)],
    );

    assert_eq!(code, 3);
    assert!(said.contains("Pass has a folder there, and no secret"), "{said}");
}

#[test]
fn only_the_value_reaches_the_agent() {
    let Some(paper) = paper() else { return };

    let id = "7ac9cae8-5067-4faf-b6ab-acfd00e2c328";
    let place = Place::new("secret-value", "bw", "echo hunter2");

    place.tool("pass", "printf 'hunter2\\nuser: ada\\n'");

    assert_eq!(place.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    for address in [format!("bitwarden://{id}"), "pass://work/tickets".to_owned()] {
        assert_eq!(place.run(&["secret", "add", "TICKETS_TOKEN", &address]).0, 0);
        assert_eq!(place.run(&["apply", "--yes", "--allow"]).0, 0);

        assert!(place.0.read(".paper/settings.json").contains("\"hunter2\""), "{address}");
        assert_eq!(place.run(&["remove", "--yes"]).0, 0);
    }
}

#[test]
fn another_setup_costs_no_question_until_something_could_show_its_secret() {
    let Some(paper) = paper() else { return };

    let place = Place::new("secret-other", "op", "printf hunter2");
    let other = r#"pub agent other { targets = [paper], instructions = "Read." }"#;

    fs::write(place.0.0.join("other.keela"), other.replace(", ", "\n")).unwrap();

    assert_eq!(place.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);
    assert_eq!(place.run(&["secret", "add", "TICKETS_TOKEN", PLACE]).0, 0);
    assert_eq!(place.run(&["apply", "--yes", "--allow"]).0, 0);

    let (code, _, said) = place.run(&["apply", "other.keela", "--yes", "--allow"]);

    assert_eq!(code, 0, "{said}");

    place.calls();

    assert_eq!(place.run(&["plan", "other.keela"]).0, 0);
    assert_eq!(place.calls(), [""; 0]);

    let file = place.0.0.join(".paper/other.md");
    let edited = fs::read_to_string(&file).unwrap().replace("Read.", "Use hunter2.");

    fs::write(&file, edited).unwrap();

    let (_, planned, _) = place.run(&["plan", "other.keela"]);

    assert!(planned.contains("+ Read."), "{planned}");
    assert!(!planned.contains("hunter2"), "{planned}");
    assert_eq!(place.calls().len(), 1);

    place.tool("op", "echo locked >&2; exit 1");

    let (_, planned, _) = place.run(&["plan", "other.keela"]);

    assert!(!planned.contains("hunter2") && !planned.contains("+ Read."), "{planned}");

    assert!(
        planned.contains(
            "The value of `TICKETS_TOKEN` was used here before, so what could show it is covered: 1Password says: locked.\n"
        ),
        "{planned}"
    );
}

#[test]
fn what_is_no_place_starts_nothing() {
    let place = Place::new("secret-wrong", "op", "printf hunter2");

    for tool in ["bw", "pass"] {
        place.tool(tool, "echo hunter2");
    }

    for (name, address, why) in [
        ("lower", PLACE, "This is no name of a secret"),
        ("1A", PLACE, "This is no name of a secret"),
        ("A", "hunter2", "This is no place in a password manager that Keela knows"),
        ("A", "op://Work", "1Password has no such place"),
        ("A", "op://Work//token", "1Password has no such place"),
        ("A", "op://Work/\u{1b}[2J/token", "1Password has no such place"),
        ("A", "bitwarden://Tickets", "Bitwarden has no such place"),
        ("A", "pass://", "Pass has no such place"),
        ("A", "pass://-c", "Pass has no such place"),
        ("A", "pass://../other", "Pass has no such place"),
    ] {
        let (code, _, said) = place.run(&["secret", "add", name, address]);

        assert_eq!(code, 3, "{address}");
        assert!(said.contains(why), "{address}: {said}");

        // Somebody can write down the value itself by mistake.

        assert!(!said.contains("hunter2"), "{said}");
    }

    assert_eq!(place.calls(), [""; 0]);

    assert!(place.run(&["secret", "list"]).1.starts_with("No secret comes from"));
}
