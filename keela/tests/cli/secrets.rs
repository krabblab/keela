//! Secrets from a password manager, whose tool is made up here.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::{Folder, TEAM, paper};

struct Place(Folder);

const PLACE: &str = "op://Work/Tickets 2/token";

impl Place {
    /// A project that needs `TICKETS_TOKEN`, and a tool that writes down how somebody calls it.
    fn new(name: &str, tool: &str, script: &str) -> Self {
        let place = Self(Folder::new(name, &[("main.keela", TEAM), ("bin/none", "")]));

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

    /// How the tool was called since the last time, without the path of the tool and the folder.
    fn calls(&self) -> Vec<String> {
        let log = self.0.0.join("log");
        let text = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(&log);

        text.lines().map(|line| line.rsplit('|').next().unwrap().to_owned()).collect()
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
        added.starts_with(&format!("TICKETS_TOKEN  {PLACE}\nIt has a value there. ")),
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

    assert_eq!(place.run(&["secret", "list"]).1, format!("TICKETS_TOKEN  {PLACE}\n"));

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
        assert!(said.contains("a secret has no value here, so nothing was changed"), "{said}");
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
    assert!(said.contains("pass has a folder there, and no secret"), "{said}");
}

#[test]
fn what_is_no_place_starts_nothing() {
    let place = Place::new("secret-wrong", "op", "printf hunter2");

    for tool in ["bw", "pass"] {
        place.tool(tool, "echo hunter2");
    }

    for (name, address, why) in [
        ("lower", PLACE, "this is no name of a secret"),
        ("1A", PLACE, "this is no name of a secret"),
        ("A", "hunter2", "this is no place in a password manager that Keela knows"),
        ("A", "op://Work", "1Password has no such place"),
        ("A", "op://Work//token", "1Password has no such place"),
        ("A", "op://Work/\u{1b}[2J/token", "1Password has no such place"),
        ("A", "bitwarden://Tickets", "Bitwarden has no such place"),
        ("A", "pass://", "pass has no such place"),
        ("A", "pass://-c", "pass has no such place"),
        ("A", "pass://../other", "pass has no such place"),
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
