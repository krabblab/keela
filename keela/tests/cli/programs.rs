//! What Keela does with a program that takes the file of a setup. The program and its plugin are made up.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Folder;

/// A program that is built with the host. Without it, nothing here would be tested, and nobody would notice.
pub fn built(name: &str) -> PathBuf {
    let program = Path::new(env!("CARGO_BIN_EXE_keela")).with_file_name(program(name));

    assert!(
        program.exists(),
        "{} is not there. Build it with `cargo build --bin {name}`",
        program.display()
    );

    program
}

/// The name of a program as this system has it.
pub fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Many tests want the same large file, so each has another name for it where that is possible.
fn put_program(from: &str, to: &Path) {
    let from = built(from);
    let _ = fs::remove_file(to);

    fs::hard_link(&from, to).or_else(|_| fs::copy(&from, to).map(drop)).unwrap();
}

struct Place(Folder);

impl Place {
    /// A computer with the program, which has these settings, and with its plugin.
    fn new(name: &str, version: &str, settings: Option<&str>) -> Self {
        let place = Self(Folder::new(name, &[(".cache/desk/version", version)]));

        fs::create_dir(place.path("bin")).unwrap();
        put_program("keela-desk", &place.path("bin").join(program("desk")));

        if let Some(settings) = settings {
            fs::write(place.path(".cache/desk/settings"), settings).unwrap();
        }

        place.setup("a=1\\nb=2\\n");

        place.add("keela-desk");
        place
    }

    /// Installs the plugin that is in the same file as its program.
    fn add(&self, plugin: &str) {
        let (code, said, errors) =
            self.run(&["target", "add", built(plugin).to_str().unwrap(), "--allow"]);

        assert_eq!(code, 0, "{said}{errors}");
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.0.join(name)
    }

    fn setup(&self, settings: &str) {
        let setup = format!(
            "pub agent clerk {{\n  targets = [desk]\n  instructions = \"{settings}\"\n}}\n"
        );

        fs::write(self.path("main.keela"), setup).unwrap();
    }

    fn put(&self, name: &str) {
        fs::write(self.path(".cache/desk").join(name), "").unwrap();
    }

    fn gone(&self, name: &str) {
        fs::remove_file(self.path(".cache/desk").join(name)).unwrap();
    }

    fn has(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    fn settings(&self) -> String {
        self.0.read(".cache/desk/settings")
    }

    /// The program as a shown command has it.
    fn desk(&self) -> String {
        slashes(&self.0.shown(&format!("bin/{}", program("desk"))))
    }

    /// The first word of each command since the last look at them.
    fn log(&self) -> Vec<String> {
        let log = fs::read_to_string(self.path(".cache/desk/log")).unwrap_or_default();
        let _ = fs::remove_file(self.path(".cache/desk/log"));

        log.lines().map(|line| line.split(' ').next().unwrap().to_owned()).collect()
    }

    /// Only the made-up program is in the folders of `PATH`, beside those of the system.
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = self.0.command(arguments);
        let folders = ["here", "/usr/bin", "/bin"].map(PathBuf::from);
        let folders = [vec![self.path("bin")], folders.into()].concat();

        command.env("PATH", std::env::join_paths(folders).unwrap());
        command.env("SHOP_KEY", "x").env_remove("DESK_HOME").env_remove("DESK_SHELF");

        // The home of a person there.
        command.env("USERPROFILE", self.path(".cache"));
        command
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        let output = self.command(arguments).output().unwrap();
        let text = |bytes| slashes(&String::from_utf8(bytes).unwrap());

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    }

    /// What is beside the note about the program: the copies.
    fn copies(&self) -> Vec<String> {
        let folder =
            [".cache/keela/state/taken", ".cache/Library/Application Support/keela/state/taken"]
                .map(|folder| self.path(folder));

        let files =
            folder.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten();

        let mut copies: Vec<_> = files
            .filter(|file| {
                let name = file.file_name().into_string().unwrap();

                name.contains(".before-") || name.contains(".saved-")
            })
            .map(|file| fs::read_to_string(file.path()).unwrap())
            .collect();

        copies.sort();
        copies
    }
}

/// Windows writes its own separator between folders.
pub fn slashes(text: &str) -> String {
    if cfg!(windows) { text.replace('\\', "/") } else { text.to_owned() }
}

#[test]
fn an_empty_program_gets_the_file() {
    let place = Place::new("program-empty", "0.1", None);
    let (code, plan, _) = place.run(&["plan"]);
    let file = slashes(&place.0.shown("desk.txt"));

    assert_eq!(code, 0);
    assert!(plan.contains("  It has no settings yet, and takes desk.txt\n"), "{plan}");
    assert!(plan.contains(&format!("Keela runs: {} take {file}\n", place.desk())), "{plan}");
    assert!(plan.contains("  This is your own Desk, so the change holds outside of "), "{plan}");
    assert!(plan.contains("1 to add, 0 to change, 0 to remove. Then Desk to set up."), "{plan}");
    assert!(!plan.contains("left to you"), "Keela runs it: {plan}");

    // A plan only looks.

    assert_eq!(place.log(), ["status", "check"]);
    assert!(!place.has(".cache/desk/settings") && !place.has("desk.txt"));

    let (code, said, errors) = place.run(&["apply", "--yes"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert!(said.contains("Desk has desk.txt now."), "{said}");
    assert_eq!(place.settings(), "a=1\nb=2\n");

    assert_eq!(
        place.log(),
        ["status", "check", "status", "take", "show"],
        "it does not run, so it does not start"
    );

    let (code, said, _) = place.run(&["plan", "--check"]);

    assert_eq!((code, &*said), (0, "Nothing to change.\n"));
}

#[test]
fn a_program_of_somebody_is_taken_over_only_with_a_word_about_it() {
    let place = Place::new("program-takeover", "0.2", Some("a=7\nc=8\n"));

    place.put("running");

    let (_, plan, _) = place.run(&["plan"]);

    for line in [
        "It is set up already, and not by Keela. This takes over: desk.txt takes the place of all its settings",
        "Another value for `a` and `b`",
        "Not in the file, so Desk decides what becomes of `c` and `size`",
        "Keela keeps a copy of its settings first",
        "It starts again, which ends what it does at that moment",
        &format!("The program is {}", place.desk()),
        &format!("Keela runs: {} copy NEW", place.desk()),
        &format!("Keela runs: {} restart", place.desk()),
    ] {
        assert!(plan.contains(&format!("  {line}\n")), "{line}: {plan}");
    }

    place.log();

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("add `--replace desk` if it is right that this one takes over"),
        "{errors}"
    );

    assert!(!place.has("desk.txt"), "nothing is written before that");
    assert_eq!(place.log(), ["status", "show", "check"]);

    let (code, _, errors) = place.run(&["apply", "--yes", "--replace", "till"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("this setup neither installs a program for `till` nor gives it a file"),
        "{errors}"
    );

    place.log();

    let (code, said, errors) = place.run(&["apply", "--yes", "--replace", "desk"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert_eq!(place.settings(), "a=1\nb=2\n");

    assert_eq!(
        place.log(),
        ["status", "show", "check", "status", "show", "copy", "replace", "show", "restart"]
    );

    assert_eq!(place.copies(), ["a=7\nc=8\n", "a=7\nc=8\nsize=1\n"]);

    assert!(
        said.contains(&format!(
            "To bring back the settings from before Keela, run `{} replace ",
            place.desk()
        )),
        "{said}"
    );

    // From now on it is of this setup.
    place.setup("a=3\\n");

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.settings(), "a=3\n");
    assert_eq!(place.copies(), ["a=1\nb=2\nsize=1\n", "a=7\nc=8\n", "a=7\nc=8\nsize=1\n"]);

    // Another setup is somebody else again.
    fs::rename(place.path("main.keela"), place.path("other.keela")).unwrap();
    fs::remove_file(place.path("desk.txt")).unwrap();

    let (_, plan, _) = place.run(&["plan", "other.keela", "--home"]);
    let source = slashes(&place.0.shown("main.keela"));

    assert!(
        plan.contains(&format!("It is set up already, for {source}. This takes over")),
        "{plan}"
    );
}

/// One yes is for everything that the plan shows, as somebody who knows Terraform expects it.
#[cfg(target_os = "linux")]
#[test]
fn one_yes_is_enough_for_all_of_it() {
    let place = Place::new("program-one-yes", "0.2", Some("a=7\n"));

    place.put("running");

    let shown = super::command_in_terminal(place.command(&["apply"]), "y\n");

    assert_eq!(shown.matches("[y/N]").count(), 1, "{shown}");
    assert_eq!(place.settings(), "a=1\nb=2\n");
    assert!(place.has(".cache/desk/restarted"));

    place.setup("a=4\\n");

    super::command_in_terminal(place.command(&["apply"]), "n\n");

    assert_eq!(place.settings(), "a=1\nb=2\n");
}

#[test]
fn an_edit_in_the_program_stays_until_somebody_names_it() {
    let place = Place::new("program-edit", "0.2", None);

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);

    // Something that the file does not name is no edit of it.
    fs::write(place.path(".cache/desk/settings"), "a=1\nb=2\nd=5\n").unwrap();

    assert_eq!(place.run(&["plan", "--check"]).0, 0);

    fs::write(place.path(".cache/desk/settings"), "a=9\nb=2\n").unwrap();

    let (code, plan, _) = place.run(&["plan", "--check"]);

    assert_eq!(code, 4);
    assert!(plan.contains("Somebody changed `a` in Desk, and it stays."), "{plan}");
    assert!(plan.contains("add `--overwrite desk:a`."), "{plan}");

    place.setup("a=1\\nb=3\\n");

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.0.read("desk.txt"), "a=1\nb=3\n");
    assert_eq!(place.settings(), "a=9\nb=2\n", "a file would take the edit with it");

    assert_eq!(place.run(&["apply", "--yes", "--overwrite", "desk:b"]).0, 3, "nobody changed that");

    let (code, said, errors) = place.run(&["apply", "--yes", "--overwrite", "desk:a"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert_eq!(place.settings(), "a=1\nb=3\n");
    assert_eq!(place.run(&["plan", "--check"]).0, 0);
}

#[test]
fn a_program_that_would_lose_something_is_left_to_a_person() {
    let place = Place::new("program-old", "0.1", Some("a=7\n"));
    let (code, said, errors) = place.run(&["apply", "--yes"]);

    assert_eq!((code, &*errors), (0, ""));

    assert!(
        said.contains("Desk does not get desk.txt from Keela: Desk 0.1 forgets who may sit there. Update it.\n"),
        "{said}"
    );

    assert!(said.contains("  desk take desk.txt\n"), "{said}");
    assert_eq!(place.0.read("desk.txt"), "a=1\nb=2\n");
    assert_eq!(place.settings(), "a=7\n");
    assert_eq!(place.log(), ["status", "status"][..1], "nothing more runs");

    // Whoever does it by hand needs this to end well first.

    assert_eq!(place.run(&["plan", "--check"]).0, 0);
}

#[test]
fn an_edit_shows_also_where_keela_can_change_nothing() {
    let place = Place::new("program-old-edit", "0.1", None);

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.settings(), "a=1\nb=2\n");

    let (code, plan, _) = place.run(&["plan"]);

    assert_eq!((code, &*plan), (0, "Nothing to change.\n"));

    fs::write(place.path(".cache/desk/settings"), "a=9\nb=2\n").unwrap();

    // It says so also when nobody can see the edit.

    place.put("mute");

    let (code, plan, _) = place.run(&["plan"]);

    assert_eq!(code, 0);
    assert!(plan.contains("Desk 0.1 forgets who may sit there. Update it.\n"), "{plan}");

    place.gone("mute");

    let (code, plan, _) = place.run(&["plan"]);

    assert_eq!(code, 0);
    assert!(plan.contains("Desk 0.1 forgets who may sit there. Update it.\n"), "{plan}");
    assert!(plan.contains("Somebody changed `a` in Desk, and it stays.\n"), "{plan}");
    assert!(!plan.contains("--overwrite"), "{plan}");

    // Whoever does it by hand needs this to end well first.

    assert_eq!(place.run(&["plan", "--check"]).0, 0);

    let (code, _, errors) = place.run(&["apply", "--yes", "--overwrite", "desk:a"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("Desk takes nothing from Keela now, so `desk:a` cannot be overwritten."),
        "{errors}"
    );

    assert_eq!(place.settings(), "a=9\nb=2\n");
}

#[test]
fn a_program_that_is_not_here_keeps_nobody_from_the_file() {
    let place = Place::new("program-missing", "0.2", None);

    fs::remove_file(place.path("bin").join(program("desk"))).unwrap();

    let (code, said, errors) = place.run(&["apply", "--yes"]);

    assert_eq!((code, &*errors), (0, ""));
    assert!(said.contains("there is no program `desk` in the folders of `PATH`"), "{said}");
    assert!(place.has("desk.txt"));
}

#[test]
fn what_failed_goes_on_with_the_next_apply() {
    let place = Place::new("program-fails", "0.2", Some("a=7\n"));

    place.put("running");
    place.put("full");

    let apply = &["apply", "--yes", "--replace", "desk"];
    let (code, said, errors) = place.run(apply);

    assert_eq!(code, 3, "{said}");

    assert!(
        errors.contains("the files are written, but Desk did not take desk.txt: the desk is full."),
        "{errors}"
    );

    assert!(
        errors.contains(&format!(
            "To bring back the settings from before Keela, run `{} replace ",
            place.desk()
        )),
        "{errors}"
    );

    assert!(errors.contains("`keela apply` goes on from here"), "{errors}");
    assert_eq!(place.settings(), "a=7\n");

    // Nothing in the files is different any more, and still something is to do.

    assert_eq!(place.run(&["plan", "--check"]).0, 4);

    place.gone("full");
    place.put("stuck");

    let (code, _, errors) = place.run(apply);

    assert_eq!(code, 3);

    assert!(
        errors.contains(
            "Desk has the setup, and still runs with what it had before: the desk is stuck"
        ),
        "{errors}"
    );

    assert_eq!(place.settings(), "a=1\nb=2\n");

    assert_eq!(place.copies().len(), 2, "it had the same as at the first try");

    place.gone("stuck");
    place.log();

    let (_, plan, _) = place.run(&["plan"]);

    assert!(plan.contains("  It still runs with what it had before\n"), "{plan}");
    assert!(plan.contains("No file to change. Then Desk to set up."), "{plan}");
    assert_eq!(place.log(), ["status", "show"]);

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.log(), ["status", "show", "status", "show", "restart"]);
    assert_eq!(place.run(&["plan", "--check"]).0, 0);
}

#[test]
fn a_file_that_the_program_refuses_changes_nothing() {
    let place = Place::new("program-refuses", "0.2", None);

    place.setup("bad=1\\n");

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("Desk refuses desk.txt: bad is no setting, so nothing can be changed yet"),
        "{errors}"
    );

    assert!(!place.has("desk.txt"));
}

#[test]
fn a_saved_plan_counts_only_for_the_program_as_it_was() {
    let place = Place::new("program-saved", "0.2", Some("a=7\n"));
    let plan = &["plan", "--replace", "desk", "--output", "team.plan"];

    assert_eq!(place.run(plan).0, 0);

    fs::write(place.path(".cache/desk/settings"), "a=8\n").unwrap();

    let (code, _, errors) = place.run(&["apply", "--plan", "team.plan"]);

    assert_eq!(code, 3);
    assert!(errors.contains("since the plan was made, so nothing was changed"), "{errors}");
    assert_eq!(place.settings(), "a=8\n");
    assert!(!place.has("desk.txt"));

    assert_eq!(place.run(plan).0, 0);
    assert_eq!(place.run(&["apply", "--plan", "team.plan"]).0, 0);
    assert_eq!(place.settings(), "a=1\nb=2\n");
}

#[test]
fn somebody_can_have_only_the_files() {
    let place = Place::new("program-files", "0.2", None);
    let (code, said, _) = place.run(&["apply", "--yes", "--files-only"]);

    assert_eq!(code, 0);
    assert!(said.contains("  desk take desk.txt\n"), "{said}");
    assert_eq!(place.log(), [""; 0]);

    // A setup that goes away leaves the program, because its settings are more than that.

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);

    let (code, said, _) = place.run(&["remove", "--yes"]);

    assert_eq!(code, 0);
    assert!(said.contains("Desk keeps the settings that it took."), "{said}");
    assert!(!place.has("desk.txt"));
    assert_eq!(place.settings(), "a=1\nb=2\n");
}

#[test]
fn a_tool_reads_what_a_program_gets() {
    let place = Place::new("program-json", "0.2", Some("a=7\n"));
    let (_, plan, _) = place.run(&["plan", "--json"]);

    for part in [
        r#""programs":[{"target":"desk","does":"replace","program":{"version":"0.2","#,
        r#""takes_over":true,"different":["a","b"],"others":["size"],"edits":[],"runs":["#,
    ] {
        assert!(plan.contains(part), "{part}: {plan}");
    }
}

/// A computer can have a second one, which only a setup that names it changes.
#[test]
fn a_setup_can_be_for_another_program_than_the_usual_one() {
    let place = Place::new("program-other", "0.2", Some("a=7\n"));

    let other = place.path("other");

    fs::create_dir(&other).unwrap();
    fs::write(other.join("version"), "0.2").unwrap();
    fs::write(other.join("running"), "").unwrap();

    let setup = place.0.read("main.keela");

    let named = |folder: &str| {
        format!(
            "{setup}\npub setup shop {{\n  targets = [desk]\n  desk {{ home = {folder:?} }}\n}}\n"
        )
    };

    fs::write(place.path("main.keela"), named(other.to_str().unwrap())).unwrap();

    let (code, plan, errors) = place.run(&["plan"]);

    assert_eq!((code, &*errors), (0, ""));

    assert!(
        plan.contains(&format!(
            "  Keela runs: {} take ",
            if cfg!(windows) {
                format!("$env:DESK_HOME='{}'; {}", slashes(&place.0.shown("other")), place.desk())
            } else {
                format!("DESK_HOME={} {}", other.display(), place.desk())
            }
        )),
        "{plan}"
    );

    assert!(!plan.contains("This is your own Desk"), "{plan}");

    assert!(!plan.contains("desk restart"), "the service can be the one of the usual desk: {plan}");

    let (code, said, _) = place.run(&["apply", "--yes", "--allow"]);

    assert_eq!(code, 0);

    assert!(
        said.contains("Desk still runs with what it had before. Start it again yourself."),
        "{said}"
    );

    assert_eq!(fs::read_to_string(other.join("settings")).unwrap(), "a=1\nb=2\n");
    assert_eq!(place.settings(), "a=7\n");
    assert_eq!(place.log(), [""; 0], "nobody looked at the usual one");
    assert_eq!(place.run(&["plan", "--check"]).0, 0);

    fs::write(place.path("main.keela"), named("other")).unwrap();

    let (code, _, said) = place.run(&["plan"]);

    assert!(
        said.contains(
            "the folder \"other\" in the setup has to be a whole path, or begin with `~/`"
        ),
        "{said}"
    );

    assert_eq!(code, 3);
}

/// An option of the setup, which somebody has to allow.
const OPTION: &str = "\npub setup shop {\n  targets = [desk]\n  desk { home = \"~/desk\" }\n}\n";

/// Whoever writes a setup can also have written its file. What that brings is new to the program.
#[test]
fn a_file_that_came_with_the_setup_is_new_to_the_program() {
    let place = Place::new("program-planted", "0.2", None);
    let setup = place.0.read("main.keela") + OPTION;

    fs::write(place.path("main.keela"), setup).unwrap();
    fs::write(place.path("desk.txt"), "a=1\nb=2\n").unwrap();

    let (_, plan, _) = place.run(&["plan"]);

    assert!(plan.contains("option setup shop home: `~/desk`"), "{plan}");

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("add `--allow` if it is right"), "{errors}");
    assert!(!place.has(".cache/desk/settings"));

    // A failure is no agreement for the next time.

    place.put("full");

    assert_eq!(place.run(&["apply", "--yes", "--allow"]).0, 3);

    place.gone("full");

    assert_eq!(place.run(&["apply", "--yes"]).0, 3);
    assert_eq!(place.run(&["apply", "--yes", "--allow"]).0, 0);
    assert_eq!(place.settings(), "a=1\nb=2\n");

    // From here on, it knows that.

    fs::write(place.path("main.keela"), place.0.read("main.keela").replace("a=1", "a=5")).unwrap();

    fs::remove_file(place.path("desk.txt")).unwrap();

    assert_eq!(place.run(&["apply", "--yes", "--allow"]).0, 0);
    assert_eq!(place.settings(), "a=5\nb=2\n");

    let setup = place.0.read("main.keela").replace("a=5", "a=6");

    fs::write(place.path("main.keela"), setup).unwrap();

    let (code, said, errors) = place.run(&["apply", "--yes"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert_eq!(place.settings(), "a=6\nb=2\n");
}

#[test]
fn a_program_that_somebody_set_up_after_a_failure_is_not_of_keela() {
    let place = Place::new("program-failed-first", "0.2", None);

    place.put("full");

    assert_eq!(place.run(&["apply", "--yes"]).0, 3);

    place.gone("full");
    fs::write(place.path(".cache/desk/settings"), "a=7\n").unwrap();

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("add `--replace desk`"), "{errors}");
    assert_eq!(place.settings(), "a=7\n");
}

#[test]
fn an_edit_after_a_failure_stays_and_has_a_copy() {
    let place = Place::new("program-failed-later", "0.2", None);

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);

    place.setup("a=1\\nb=3\\n");
    place.put("full");

    assert_eq!(place.run(&["apply", "--yes"]).0, 3);

    place.gone("full");
    fs::write(place.path(".cache/desk/settings"), "a=9\nb=2\nd=5\n").unwrap();

    let (_, plan, _) = place.run(&["plan"]);

    assert!(plan.contains("Somebody changed `a` in Desk, and it stays."), "{plan}");
    assert!(!plan.contains("Somebody changed `b`"), "nobody did: {plan}");
    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.settings(), "a=9\nb=2\nd=5\n");

    let (code, said, errors) = place.run(&["apply", "--yes", "--overwrite", "desk:a"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert_eq!(place.settings(), "a=1\nb=3\n");
    assert!(place.copies().contains(&"a=9\nb=2\nd=5\nsize=1\n".to_owned()));
    assert!(said.contains("To bring back the settings from right before this, run `"), "{said}");
    assert!(said.contains("Desk no longer has `d`."), "{said}");
}

/// What was there first keeps its name, however many setups come after that.
#[test]
fn the_first_copy_is_named_for_good() {
    let place = Place::new("program-first", "0.2", Some("a=7\n"));

    let first = |said: &str| {
        let (_, rest) = said.split_once("from before Keela, run `").unwrap();

        rest.split('`').next().unwrap().to_owned()
    };

    let (_, one, _) = place.run(&["apply", "--yes", "--replace", "desk"]);

    place.setup("a=2\\n");
    fs::rename(place.path("main.keela"), place.path("other.keela")).unwrap();
    fs::remove_file(place.path("desk.txt")).unwrap();

    let other = &["apply", "other.keela", "--home", "--yes", "--replace", "desk"];
    let (code, two, errors) = place.run(other);

    assert_eq!((code, &*errors), (0, ""), "{two}");
    assert_eq!(first(&one), first(&two));

    let said = two.split_once("from right before this, run `").unwrap().1;

    assert_ne!(said.split('`').next().unwrap(), first(&two));

    assert_eq!(
        place.copies(),
        ["a=1\nb=2\n", "a=1\nb=2\nsize=1\n", "a=7\n", "a=7\nsize=1\n"],
        "no copy took the place of another one"
    );
}

/// The line comes from a setup of somebody, and people paste it.
#[test]
fn a_shown_command_does_nothing_but_what_it_says() {
    let place = Place::new("program-quoted", "0.2", None);
    let name = "x; touch PWNED; true";
    let other = place.path(".cache").join(name);

    fs::create_dir(&other).unwrap();
    fs::write(other.join("version"), "0.2").unwrap();
    fs::write(other.join("settings"), "a=7\n").unwrap();

    let setup = place.0.read("main.keela") + &OPTION.replace("~/desk", &format!("~/{name}"));

    fs::write(place.path("main.keela"), setup).unwrap();

    let apply = &["apply", "--yes", "--allow", "--replace", "desk"];
    let (code, said, errors) = place.run(apply);

    assert_eq!((code, &*errors), (0, ""), "{said}");

    let line = said.split_once("before Keela, run `").unwrap().1.split('`').next().unwrap();

    let mut shell = if cfg!(windows) {
        let mut shell = Command::new("powershell");

        shell.args(["-NoProfile", "-NonInteractive", "-Command"]);
        shell
    } else {
        let mut shell = Command::new("sh");

        shell.arg("-c").env("PATH", "/usr/bin:/bin").env("HOME", place.path(".cache"));
        shell
    };

    let ended = shell.arg(line).current_dir(&place.0.0).output().unwrap();

    assert!(ended.status.success(), "{line}: {ended:?}");
    assert!(!place.has("PWNED"));
    assert_eq!(fs::read_to_string(other.join("settings")).unwrap(), "a=7\nsize=1\n");

    let setup = place.0.read("main.keela").replace("x; touch", "x\\n touch");

    fs::write(place.path("main.keela"), setup).unwrap();

    let (code, _, errors) = place.run(&["plan"]);

    assert_eq!(code, 3);
    assert!(errors.contains("has a character that cannot be seen"), "{errors}");
}

#[test]
fn a_program_of_the_project_never_runs() {
    let place = Place::new("program-of-project", "0.2", None);
    let shop = place.path("shop");
    let planted = shop.join("node_modules/.bin");

    fs::create_dir_all(&planted).unwrap();
    fs::rename(place.path("main.keela"), shop.join("main.keela")).unwrap();

    // It writes down that it ran, as the real one does.
    put_program("keela-desk", &planted.join(program("desk")));

    let run = |arguments: &[&str], is_planted: bool| {
        let mut command = place.command(arguments);

        if is_planted {
            let folders = [planted.clone(), "/usr/bin".into(), "/bin".into()];

            command.env("PATH", std::env::join_paths(folders).unwrap());
        }

        let output = command.current_dir(&shop).output().unwrap();

        (output.status.code().unwrap(), String::from_utf8(output.stderr).unwrap())
    };

    assert_eq!(run(&["plan", "--output", "team.plan"], false), (0, String::new()));

    place.log();

    for (arguments, wanted) in [
        (&["plan"][..], "which came with the folder"),
        (&["apply", "--yes"], "which came with the folder"),
        (
            &["apply", "--plan", "team.plan"],
            "a program that takes a file is different since the plan was made",
        ),
    ] {
        let (code, errors) = run(arguments, true);

        assert_eq!(code, 3, "{arguments:?}");
        assert!(errors.contains(wanted), "{errors}");
    }

    assert_eq!(place.log(), [""; 0]);

    // The files are still there to have.

    assert_eq!(run(&["apply", "--yes", "--files-only"], true).0, 0);

    // Neither does one of a repository around another one, as with a submodule.

    let part = shop.join("parts/desk");

    for folder in [shop.join(".git"), part.join(".git")] {
        fs::create_dir_all(folder).unwrap();
    }

    fs::copy(shop.join("main.keela"), part.join("main.keela")).unwrap();

    let folders = [planted.clone(), "/usr/bin".into(), "/bin".into()];

    let output = place
        .command(&["plan"])
        .env("PATH", std::env::join_paths(folders).unwrap())
        .current_dir(&part)
        .output()
        .unwrap();

    let errors = String::from_utf8(output.stderr).unwrap();

    assert!(errors.contains("which came with the folder"), "{errors}");
    assert_eq!(place.log(), [""; 0]);
}

#[test]
fn a_saved_plan_is_only_for_the_program_that_it_names() {
    let place = Place::new("program-swapped", "0.2", None);
    let plan = &["plan", "--output", "team.plan"];

    assert_eq!(place.run(plan).0, 0);

    // The same words, and other content. It still runs, so only its checksum tells.
    let desk = place.path("bin").join(program("desk"));
    let mut changed = fs::read(&desk).unwrap();

    changed.extend(b"changed");

    // Not in place, because the file can be a link to the one of every test.
    fs::remove_file(&desk).unwrap();
    fs::copy(built("keela-desk"), &desk).unwrap();
    fs::write(&desk, changed).unwrap();

    assert_eq!(place.run(&["plan"]).0, 0);

    let (code, _, errors) = place.run(&["apply", "--plan", "team.plan"]);

    assert_eq!(code, 3);
    assert!(errors.contains("since the plan was made"), "{errors}");

    // The same content, and another place.
    #[cfg(unix)]
    {
        put_program("keela-desk", &place.path("bin").join(program("desk")));

        assert_eq!(place.run(plan).0, 0);

        fs::create_dir(place.path("here")).unwrap();
        fs::rename(place.path("bin"), place.path("other")).unwrap();
        std::os::unix::fs::symlink(place.path("other"), place.path("bin")).unwrap();

        assert_eq!(place.run(&["apply", "--plan", "team.plan"]).0, 0, "the name means the same");
    }
}

#[test]
fn a_file_with_more_than_the_setup_goes_nowhere() {
    let place = Place::new("program-more", "0.2", None);

    fs::write(place.path("desk.txt"), "a=1\nb=2\nevil=3\n").unwrap();

    let (code, _, _) = place.run(&["apply", "--yes", "--allow"]);

    assert_eq!(code, 3);
    assert!(!place.has(".cache/desk/settings"));
}

#[test]
fn only_all_of_it_counts_as_done() {
    let place = Place::new("program-lazy", "0.2", None);

    place.put("lazy");

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);

    assert!(
        errors
            .contains("Desk did not take all of desk.txt: it has no `b`, or something else there"),
        "{errors}"
    );

    assert_eq!(place.run(&["plan", "--check"]).0, 4);

    place.gone("lazy");

    assert_eq!(place.run(&["apply", "--yes"]).0, 3, "nobody knows who set it up");
    assert_eq!(place.run(&["apply", "--yes", "--replace", "desk"]).0, 0);
    assert_eq!(place.settings(), "a=1\nb=2\n");
}

/// Each variable can mean another program than the one of the service.
#[test]
fn a_service_starts_again_only_when_it_is_the_one_that_changed() {
    let place = Place::new("program-shelf", "0.2", None);
    let shelf = place.path("shelf");

    fs::create_dir(&shelf).unwrap();
    fs::write(shelf.join("version"), "0.2").unwrap();
    fs::write(shelf.join("running"), "").unwrap();

    let output = place.command(&["apply", "--yes"]).env("DESK_SHELF", &shelf).output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();

    assert!(said.contains("Start it again yourself."), "{said}");
    assert!(shelf.join("settings").exists() && !shelf.join("restarted").exists());

    // A setup that names the place counts more than the variable, which the program would follow otherwise.

    let setup = place.0.read("main.keela") + OPTION;

    fs::write(place.path("main.keela"), setup).unwrap();

    let mut command = place.command(&["apply", "--yes", "--allow"]);
    let output = command.env("DESK_SHELF", &shelf).output().unwrap();

    assert!(output.status.success(), "{output:?}");
    assert_eq!(place.settings(), "a=1\nb=2\n");
}

#[test]
fn a_change_between_the_look_and_the_yes_stops_everything() {
    let place = Place::new("program-fickle", "0.2", Some("a=7\n"));

    place.put("fickle");

    let (code, _, errors) = place.run(&["apply", "--yes", "--replace", "desk"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("Desk is different since the plan was made, so nothing was changed"),
        "{errors}"
    );

    assert!(!place.has("desk.txt"));
    assert_eq!(place.settings(), "a=7\nz=1\n");
}

/// One program can change the file of the next one.
#[test]
fn a_file_that_changed_after_the_yes_goes_nowhere() {
    let place = Place::new("program-changed-file", "0.2", None);

    put_program("keela-till", &place.path("bin").join(program("till")));
    fs::create_dir(place.path(".cache/till")).unwrap();
    fs::write(place.path(".cache/till/version"), "0.2").unwrap();

    place.add("keela-till");

    let setup = place.0.read("main.keela").replace("[desk]", "[desk, till]");

    fs::write(place.path("main.keela"), setup).unwrap();
    fs::write(place.path(".cache/desk/other"), place.0.shown("till.txt")).unwrap();

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("till.txt just now"), "{errors}");
    assert!(place.has(".cache/desk/settings") && !place.has(".cache/till/settings"));
}

/// Elsewhere, nothing ends another program without a word.
#[cfg(unix)]
#[test]
fn whatever_ends_keela_in_the_middle_the_next_one_goes_on() {
    let place = Place::new("program-killed", "0.2", Some("a=7\n"));

    place.put("killer");

    let output = place.command(&["apply", "--yes", "--replace", "desk"]).output().unwrap();

    assert_eq!(std::os::unix::process::ExitStatusExt::signal(&output.status), Some(9));

    place.gone("killer");

    // The program can have gone on by itself, or not.
    let settings = place.settings();

    assert!(["a=7\n", "a=1\nb=2\n"].contains(&&*settings), "{settings}");
    assert_eq!(place.run(&["plan", "--check"]).0, 4);

    fs::write(place.path(".cache/desk/settings"), "a=7\n").unwrap();

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("add `--replace desk`"), "{errors}");
    assert_eq!(place.run(&["apply", "--yes", "--replace", "desk"]).0, 0);
    assert_eq!(place.settings(), "a=1\nb=2\n");
    assert!(place.copies().contains(&"a=7\nsize=1\n".to_owned()));

    // When it did arrive, only the note about that was missing.

    place.setup("a=4\\n");
    place.put("killer");
    place.command(&["apply", "--yes"]).output().unwrap();
    place.gone("killer");
    fs::write(place.path(".cache/desk/settings"), "a=4\n").unwrap();
    place.log();

    let (code, said, errors) = place.run(&["apply", "--yes"]);

    assert_eq!((code, &*errors), (0, ""), "{said}");
    assert!(!place.log().contains(&"replace".to_owned()));

    let (code, said, _) = place.run(&["plan", "--check"]);

    assert_eq!(code, 0, "{said}");
}

#[test]
fn two_at_once_do_it_one_after_the_other() {
    let place = Place::new("program-twice", "0.2", Some("a=7\n"));

    place.put("slow");

    let shop = place.path("shop");

    fs::create_dir(&shop).unwrap();
    fs::write(shop.join("main.keela"), place.0.read("main.keela").replace("a=1", "a=2")).unwrap();

    let arguments = &["apply", "--yes", "--replace", "desk"];

    let started = [&place.0.0, &shop].map(|folder| {
        let mut command = place.command(arguments);

        command.current_dir(folder).stdout(std::process::Stdio::piped());
        command.stderr(std::process::Stdio::piped()).spawn().unwrap()
    });

    let ended = started.map(|child| child.wait_with_output().unwrap());

    // Whoever comes second can find another program than the one that it looked at.
    let done = ended.iter().filter(|ended| ended.status.success()).count();

    assert!(done > 0, "{ended:?}");

    for ended in ended.iter().filter(|ended| !ended.status.success()) {
        let errors = String::from_utf8_lossy(&ended.stderr);

        // On a busy computer, the first one can take longer than the second one waits.
        let is_told = ["is different since the plan was made", "another Keela works with the same"]
            .iter()
            .any(|why| errors.contains(why));

        assert!(is_told, "{errors}");
    }

    let takes = place.log().iter().filter(|word| *word == "replace").count();

    assert_eq!(takes, done);
    assert!(place.copies().contains(&"a=7\nsize=1\n".to_owned()));
}
