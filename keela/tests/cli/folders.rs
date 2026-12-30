//! Folders of agents that are really somewhere else.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Folder, paper, with_secret};

const AGENT: &str = r#"pub agent reviewer {
  targets = [paper]
  instructions = "Look for bugs."
}
"#;

const APPLY: [&str; 4] = ["apply", "--home", "--yes", "--allow"];

/// A project beside a home with an installed target, and a folder for settings with `desk` in it.
fn place(name: &str) -> Option<Folder> {
    let paper = paper()?;
    let files = [("main.keela", AGENT), ("dots/desk/mine.md", "Mine."), (".cache/none", "")];
    let folder = Folder::new(name, &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    Some(folder)
}

/// The path as Keela shows it, with the separator that the tests make of the one on Windows.
fn shown(path: &Path) -> String {
    let real = path.canonicalize().unwrap().display().to_string();

    real.trim_start_matches(r"\\?\").replace('\\', "/")
}

fn home(folder: &Folder) -> PathBuf {
    folder.0.join(".cache")
}

#[test]
fn a_setup_goes_where_a_folder_really_is() {
    let Some(folder) = place("folder-moved") else { return };

    let desk = shown(&folder.0.join("dots/desk"));

    // As with a variable of the agent, there is nothing in the usual place.
    let (code, added, said) = folder.run(&["folder", "add", "~/.paper/", "dots/desk"]);

    assert_eq!((code, said.as_str()), (0, ""), "{added}");
    assert!(added.starts_with(&format!("▌ Folders\n└─ .paper\n   └─ {desk}\n")), "{added}");
    assert_eq!(folder.run(&["folder", "list"]).1, format!("▌ Folders\n└─ .paper\n   └─ {desk}\n"));

    let (code, planned, _) = folder.run(&["plan", "--home", "--output", "home.plan"]);

    assert_eq!(code, 0, "{planned}");
    assert!(planned.contains(&format!("─ .paper is {desk}\n")), "{planned}");

    let (_, json, _) = folder.run(&["plan", "--home", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(json["planned"]["folders"][0]["folder"], ".paper");

    // A saved plan is for the folder that it showed.

    assert_eq!(folder.run(&["folder", "remove", ".paper"]).0, 0);

    let (code, _, said) = folder.run(&["apply", "--plan", "home.plan", "--allow"]);

    assert_eq!(code, 3);
    assert!(said.contains("A folder is somewhere else since the plan was made"), "{said}");
    assert!(!home(&folder).join(".paper").exists());

    assert_eq!(folder.run(&["folder", "add", ".paper", "dots/desk"]).0, 0);

    let (code, _, said) = folder.run(&APPLY);

    assert_eq!(code, 0, "{said}");
    assert!(folder.read("dots/desk/reviewer.md").contains("Look for bugs."));
    assert!(!home(&folder).join(".paper").exists());
    assert_eq!(folder.run(&["plan", "--home", "--check"]).0, 0);

    // What Keela has there would get lost.
    for arguments in [&["folder", "remove", ".paper"][..], &["folder", "add", ".paper", "dots"]] {
        let (code, _, said) = folder.run(arguments);

        assert_eq!(code, 3);
        assert!(said.contains("has something in .paper. Take it away with `keela remove --home`"));
    }

    let exported = folder.run(&["export", "paper", "--home", "--output", "mine.keela"]);

    assert_eq!(exported.0, 0, "{exported:?}");
    assert!(folder.read("mine.keela").contains("Look for bugs."));

    assert_eq!(folder.run(&["remove", "--home", "--yes"]).0, 0);
    assert!(!folder.0.join("dots/desk/reviewer.md").exists());
    assert_eq!(folder.read("dots/desk/mine.md"), "Mine.");

    // The place stays known when no setup is there any more.

    assert_eq!(folder.run(&["folder", "list"]).1, format!("▌ Folders\n└─ .paper\n   └─ {desk}\n"));

    let (code, removed, _) = folder.run(&["folder", "remove", ".paper"]);

    assert_eq!(code, 0);
    assert!(removed.contains("It changed nothing in "), "{removed}");
    assert_eq!(folder.run(&["folder", "remove", ".paper"]).0, 3);
}

#[test]
fn only_a_folder_that_a_target_uses_can_be_somewhere_else() {
    let Some(folder) = place("folder-wrong") else { return };

    fs::create_dir_all(home(&folder).join(".paper")).unwrap();

    for (name, path, why) in [
        ("../other", "dots/desk", "is no folder in your home"),
        ("/etc", "dots/desk", "is no folder in your home"),
        (".", "dots/desk", "is no folder in your home"),
        (".pap", "dots/desk", "No installed target has a folder .pap in your home"),
        (".paper", "dots/none", "is no folder that is there"),
        (".paper", "dots/desk/mine.md", "is no folder that is there"),
        (".paper", ".cache/.paper", "is its usual place already"),
    ] {
        let (code, _, said) = folder.run(&["folder", "add", name, path]);

        assert_eq!(code, 3, "{name} {path}");
        assert!(said.contains(why), "{name} {path}: {said}");
    }

    assert!(folder.run(&["folder", "list"]).1.starts_with("Every folder is in its usual place."));
}

#[cfg(unix)]
#[test]
fn a_link_is_refused_until_somebody_says_that_it_is_right() {
    use std::os::unix::fs::symlink;

    let Some(folder) = place("folder-link") else { return };

    let desk = shown(&folder.0.join("dots/desk"));
    let link = home(&folder).join(".paper");

    symlink(&desk, &link).unwrap();

    let (code, planned, _) = folder.run(&["plan", "--home"]);

    assert_eq!(code, 3);

    assert!(
        planned.contains(&format!(
            ".paper is a link, and Keela writes through none. Put the real folder there. Or, when you made that \
             link and {desk} is right, say so with `keela folder add .paper {desk}`"
        )),
        "{planned}"
    );

    fs::create_dir_all(folder.0.join("dots/other")).unwrap();

    let (code, _, said) = folder.run(&["folder", "add", ".paper", "dots/other"]);

    assert_eq!(code, 3);
    assert!(said.contains("so its agent does not look in dots/other"), "{said}");

    assert_eq!(folder.run(&["folder", "add", ".paper", &desk]).0, 0);
    assert_eq!(folder.run(&APPLY).0, 0);
    assert!(folder.read("dots/desk/reviewer.md").contains("Look for bugs."));

    // Somebody else can change a link, and Keela goes where its person said.
    fs::remove_file(&link).unwrap();
    symlink(folder.0.join("dots/other"), &link).unwrap();

    let (code, planned, _) = folder.run(&["plan", "--home"]);

    assert_eq!(code, 3);
    assert!(planned.contains(".paper is a link that does not lead to"), "{planned}");

    // A link further inside is still none that anybody named.
    fs::remove_file(&link).unwrap();
    symlink(&desk, &link).unwrap();
    fs::rename(folder.0.join("dots/desk/reviewer.md"), folder.0.join("dots/other/a.md")).unwrap();
    symlink(folder.0.join("dots/other/a.md"), folder.0.join("dots/desk/reviewer.md")).unwrap();

    let (code, planned, _) = folder.run(&["plan", "--home"]);

    assert_eq!(code, 3);
    assert!(planned.contains(".paper/reviewer.md is a link"), "{planned}");
}

/// What most people do one day: the folder moves to their settings, and a link takes its place.
#[cfg(unix)]
#[test]
fn a_folder_can_move_with_what_keela_has_in_it() {
    let Some(folder) = place("folder-moves-on") else { return };

    assert_eq!(folder.run(&APPLY).0, 0);

    let link = home(&folder).join(".paper");
    let real = folder.0.join("dots/paper");

    fs::rename(&link, &real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();

    assert_eq!(folder.run(&["plan", "--home"]).0, 3);

    let (code, _, said) = folder.run(&["folder", "add", ".paper", "dots/paper"]);

    assert_eq!(code, 0, "{said}");
    assert_eq!(folder.run(&["plan", "--home", "--check"]).0, 0);

    // One folder of many in there, as that of a skill, can have a link of its own.
    fs::create_dir(folder.0.join("dots/skill")).unwrap();
    std::os::unix::fs::symlink(folder.0.join("dots/skill"), real.join("skill")).unwrap();

    assert_eq!(folder.run(&["folder", "add", ".paper/skill", "dots/skill"]).0, 0);

    assert_eq!(folder.run(&["remove", "--home", "--yes"]).0, 0);
    assert!(!real.join("reviewer.md").exists());
}

/// The repository around the real folder counts, and not the one around the home.
#[cfg(unix)]
#[test]
fn a_secret_in_a_repository_with_settings_is_a_warning() {
    let Some(folder) = place("folder-git") else { return };

    fs::write(folder.0.join("main.keela"), super::TEAM).unwrap();

    let mut git = std::process::Command::new("git");

    git.args(["init", "-q", "dots"]).current_dir(&folder.0);

    if !git.status().is_ok_and(|status| status.success()) {
        return;
    }

    assert_eq!(folder.run(&["folder", "add", ".paper", "dots/desk"]).0, 0);

    let (code, planned, _) = with_secret(&folder, &["plan", "--home", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&planned).unwrap();

    assert_eq!(code, 0);

    let exposed = &json["planned"]["exposed"][0];

    assert_eq!(exposed["path"], ".paper/settings.json");
    assert_eq!((&exposed["folder"], &exposed["to"]), (&".paper".into(), &"next_commit".into()));
}
