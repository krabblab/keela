//! What Keela does with a program that takes the file of a setup. The program and its plugin are made up.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use super::Folder;

/// Has settings as lines in its home, and writes down everything that it is told. It fails when it gets more of the
/// environment than its plugin names.
const PROGRAM: &str = r#"#!/bin/sh
cd "${DESK_HOME:-$HOME/desk}" || exit 9
[ -z "$SHOP_KEY" ] || exit 8
case ":$PATH:" in *:here:*) exit 8 ;; esac
echo "$*" >> log
no() { echo "$1" >&2; exit 1; }
has() { [ -e "$1" ] && echo true || echo false; }

case "$1" in
  status) echo "$(cat version) $PWD $(has settings) $(has running)" ;;
  check) if grep -q '^bad=' "$2"; then no "bad is no setting"; fi ;;
  show) { cat settings; echo "size=1"; } > "$2" ;;
  copy) cp settings "$2" ;;
  take) if [ -e settings ]; then no "there are settings already"; fi; cp "$2" settings ;;
  replace) if [ -e full ]; then no "the desk is full"; fi; cp "$2" settings ;;
  restart) if [ -e stuck ]; then no "the desk is stuck"; fi; touch restarted ;;
esac
"#;

/// Writes the instructions of an agent into the file, and reads what the program says.
const PLUGIN: &str = r#"#!/bin/sh
question=$(cat)
part() { printf '%s' "$question" | sed "s/.*\"$1\":\"\([^\"]*\)\".*/\1/"; }
answer() { printf '%s\n' "{\"protocol\":2,\"answer\":{$1}}"; }

case "$question" in
  *'"took":'*'"status":1'*) answer "\"failed\":\"$(part errors | sed 's/\\n$//')\"" ;;

  *'"took":'*'"does":"look"'*)
    set -- $(part output | sed 's/\\n$//')
    cannot=
    if [ "$1 $3" = "0.1 true" ]; then cannot=',"cannot":"Desk 0.1 forgets who may sit there. Update it"'; fi
    answer "\"took\":{\"stands\":{\"version\":\"$1\",\"home\":\"$2\",\"is_set_up\":$3,\"is_running\":$4$cannot}}" ;;

  *'"took":'*'"does":"show"'*)
    settings=
    for line in $(printf '%b' "$(part file)"); do
      settings="$settings,{\"name\":\"${line%%=*}\",\"value\":\"${line#*=}\"}"
    done
    answer "\"took\":{\"settings\":[${settings#,}]}" ;;

  *'"took":'*) answer '"took":{"done":{"at":null}}' ;;

  *'"write":'*)
    text=$(printf '%s' "$question" | sed 's/.*"name":"instructions","value":{"text":"\([^"]*\)".*/\1/')
    answer "\"write\":{\"outputs\":[{\"file\":{\"path\":\"desk.txt\",\"text\":\"$text\"}}],\"commands\":[{\"words\":[\"desk\",\"take\",\"desk.txt\"],\"why\":\"So\",\"when\":\"Then\"}]}" ;;

  *) answer '"description":{"name":"desk","title":"Desk","version":"1","features":[{"of":"agent","field":"instructions"}],"options":[{"of":"setup","name":"home","takes":"text","note":"Where it is"}],"places":[{"scope":"project","path":"desk.txt"},{"scope":"home","path":"desk.txt"}],"programs":["desk"],"takes":{"program":"desk","file":"desk.txt","steps":[{"does":"look","commands":[[{"text":"status"}]]},{"does":"check","commands":[[{"text":"check"},"file"]]},{"does":"show","commands":[[{"text":"show"},"new"]]},{"does":"save","commands":[[{"text":"copy"},"new"]]},{"does":"take","commands":[[{"text":"take"},"file"]]},{"does":"replace","commands":[[{"text":"replace"},"file"]]},{"does":"restart","commands":[[{"text":"restart"}]]}],"variables":["DESK_HOME"],"folder":{"option":"home","variable":"DESK_HOME"}}}' ;;
esac
"#;

struct Place(Folder);

impl Place {
    /// A computer with the program, which has these settings, and with its plugin.
    fn new(name: &str, version: &str, settings: Option<&str>) -> Self {
        let place =
            Self(Folder::new(name, &[("desk.sh", PLUGIN), (".cache/desk/version", version)]));

        fs::create_dir(place.path("bin")).unwrap();
        fs::write(place.path("bin/desk"), PROGRAM).unwrap();
        fs::set_permissions(place.path("bin/desk"), fs::Permissions::from_mode(0o755)).unwrap();

        if let Some(settings) = settings {
            fs::write(place.path(".cache/desk/settings"), settings).unwrap();
        }

        place.setup("a=1\\nb=2\\n");

        assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

        place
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
        command.env("SHOP_KEY", "x").env_remove("DESK_HOME");
        command
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        let output = self.command(arguments).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();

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

#[test]
fn an_empty_program_gets_the_file() {
    let place = Place::new("program-empty", "0.1", None);
    let (code, plan, _) = place.run(&["plan"]);
    let file = place.0.shown("desk.txt");

    assert_eq!(code, 0);
    assert!(plan.contains("  It has no settings yet, and takes desk.txt\n"), "{plan}");
    assert!(plan.contains(&format!("Keela runs: desk take {file}\n")), "{plan}");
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
        "Keela runs: desk copy NEW",
        "Keela runs: desk restart",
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
    assert!(errors.contains("no program of `till` takes a file of this setup"), "{errors}");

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
        said.contains("To bring back the settings from before Keela, run `desk replace /"),
        "{said}"
    );

    // From now on it is of this setup.
    place.setup("a=3\\n");

    assert_eq!(place.run(&["apply", "--yes"]).0, 0);
    assert_eq!(place.settings(), "a=3\n");
    assert_eq!(place.copies().len(), 2, "the copy from before Keela is the one to keep");

    // Another setup is somebody else again.
    fs::rename(place.path("main.keela"), place.path("other.keela")).unwrap();
    fs::remove_file(place.path("desk.txt")).unwrap();

    let (_, plan, _) = place.run(&["plan", "other.keela", "--home"]);
    let source = place.0.shown("main.keela");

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
fn a_program_that_is_not_here_keeps_nobody_from_the_file() {
    let place = Place::new("program-missing", "0.2", None);

    fs::remove_file(place.path("bin/desk")).unwrap();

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
        errors.contains("To bring back the settings from before Keela, run `desk replace /"),
        "{errors}"
    );

    assert!(errors.contains("`keela apply` goes on from here"), "{errors}");
    assert_eq!(place.settings(), "a=7\n");

    // Nothing in the files is different any more, and still something is to do.

    assert_eq!(place.run(&["plan", "--check"]).0, 4);

    place.gone("full");
    place.put("stuck");

    let (code, _, errors) = place.run(&["apply", "--yes"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains(
            "Desk has the setup, and still runs with what it had before: the desk is stuck"
        ),
        "{errors}"
    );

    assert_eq!(place.settings(), "a=1\nb=2\n");

    assert_eq!(
        place.copies().len(),
        2,
        "what was there before Keela is kept, and not what came in between"
    );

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
        r#""takes_over":true,"different":["a","b"],"others":["size"],"edits":[],"runs":["desk copy NEW","desk replace /"#,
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
        plan.contains(&format!("  Keela runs: DESK_HOME={} desk take /", other.display())),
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
