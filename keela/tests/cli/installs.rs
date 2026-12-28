//! What Keela does with a program that a setup wants with `version`. The program, its plugin, and its host are made up.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::{Compression, write::GzEncoder};
use keela_host::checksum;

use super::Folder;
use super::programs::{built, program, slashes};

const SETUP: &str = "pub setup machine {
  targets = [loom]
  instructions = \"Weave\"

  loom { version = \"1.4.0\" }
}
";

struct Place(Folder);

impl Place {
    /// A computer without the program, whose vendor has these versions. The last one is the newest.
    fn new(name: &str, versions: &[&str]) -> Self {
        Self::with("loom", SETUP, name, versions)
    }

    /// The same for another program.
    fn with(program: &str, setup: &str, name: &str, versions: &[&str]) -> Self {
        let place = Self(Folder::new(name, &[("main.keela", setup)]));

        for version in versions {
            place.publish_of(program, version, version);
        }

        let plugin = built(&format!("keela-{program}"));

        let (code, said, errors) =
            place.run(&["target", "add", plugin.to_str().unwrap(), "--allow"]);

        assert_eq!(code, 0, "{said}{errors}");

        place
    }

    /// Puts a version on the host. Its program says `says`.
    fn publish(&self, version: &str, says: &str) {
        self.publish_of("loom", version, says);
    }

    fn publish_of(&self, name: &str, version: &str, says: &str) {
        let mut whole = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));

        let of = name;

        let mut add = |name: &str, text: &[u8]| {
            let mut header = tar::Header::new_ustar();

            header.set_size(text.len() as u64);
            header.set_mode(0o755);
            whole.append_data(&mut header, format!("{of}-{version}/{name}"), text).unwrap();
        };

        let program = fs::read(built(&format!("keela-{of}"))).unwrap();

        add(&format!("bin/{of}{}", std::env::consts::EXE_SUFFIX), &program);
        add(&format!("bin/{of}d{}", std::env::consts::EXE_SUFFIX), b"nobody starts it here");
        add("version", says.as_bytes());

        let whole = whole.into_inner().unwrap().finish().unwrap();
        let host = self.path(&format!("hosts/{of}.example"));
        let folder = host.join(version);

        fs::create_dir_all(&folder).unwrap();

        let mut sums = String::new();

        for system in ["linux", "musl", "macos", "windows"] {
            let name = format!("{of}-{system}-{}.tar.gz", std::env::consts::ARCH);

            fs::write(folder.join(&name), &whole).unwrap();
            sums += &format!("{}  {name}\n", checksum(&whole));
        }

        fs::write(folder.join("SHA256SUMS"), sums).unwrap();
        fs::write(host.join("latest"), format!("{version}\n")).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.0.join(name)
    }

    fn wants(&self, version: &str) {
        fs::write(self.path("main.keela"), SETUP.replace("1.4.0", version)).unwrap();
    }

    /// Where people call a program.
    fn at(&self, name: &str) -> PathBuf {
        let name = if cfg!(windows) { format!("{name}.cmd") } else { name.to_owned() };

        self.path(".cache/.local/bin").join(name)
    }

    /// What the program says to somebody who calls it.
    fn says(&self) -> String {
        let output = Command::new(self.at("loom"))
            .arg("--version")
            .env("LOCALAPPDATA", self.path(".cache"))
            .output()
            .unwrap();

        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = self.0.command(arguments);
        let folders = [".cache/.local/bin", "bin"].map(|folder| self.path(folder));
        let folders = [folders.into(), vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")]];

        command
            .env("PATH", std::env::join_paths(folders.concat()).unwrap())
            .env("USERPROFILE", self.path(".cache"))
            .env("KEELA_TEST_HOSTS", self.path("hosts"));

        command
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        said(self.command(arguments))
    }

    fn apply(&self, more: &[&str]) -> (i32, String, String) {
        self.run(&[&["apply", "--home", "--yes", "--install"], more].concat())
    }

    /// The versions that are still on the disk.
    fn kept(&self) -> Vec<String> {
        let folders = [".cache/keela", ".cache/Library/Application Support/keela"];
        let folders = folders.map(|folder| self.path(folder).join("programs/loom"));

        let mut names: Vec<_> = folders
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok())
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();

        names.sort();
        names
    }
}

fn said(mut command: Command) -> (i32, String, String) {
    let output = command.output().unwrap();
    let text = |bytes| slashes(&String::from_utf8(bytes).unwrap());

    (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
}

fn shown(path: &Path) -> String {
    slashes(&path.display().to_string())
}

/// A program of somebody else, which says this version.
#[cfg(unix)]
fn put(path: &Path, version: &str) {
    use std::os::unix::fs::PermissionsExt;

    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\necho loom {version}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_program_comes_with_its_settings_and_goes_with_them() {
    let place = Place::new("install-empty", &["1.4.0", "1.5.0"]);
    let at = shown(&place.at("loom"));
    let (code, plan, errors) = place.run(&["plan", "--home"]);

    assert_eq!(code, 0, "{errors}");
    assert!(plan.contains(&format!("└─ + install Loom 1.4.0 as {at}\n")), "{plan}");
    assert!(plan.contains("From loom.example, with the SHA-256"), "{plan}");
    assert!(plan.contains("You call it with `loom` and `loomd`\n"), "{plan}");
    assert!(plan.contains("1 program to install.\n1 to add"), "{plan}");
    assert_eq!(place.run(&["plan", "--home", "--check"]).0, 4);
    assert!(!place.at("loom").exists(), "a plan only looks");

    let (code, said, errors) = place.apply(&[]);

    assert_eq!(code, 0, "{errors}");

    assert!(
        said.contains("✓ Gave the setup `main` to Loom, with 1 added in ")
            && said.contains(".\n1 program installed.\n"),
        "{said}"
    );

    assert!(!said.contains("is not in `PATH`"), "{said}");
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
    assert!(place.at("loomd").exists());
    assert_eq!(place.0.read(".cache/.loom/pattern.txt"), "Weave");

    // Somebody took one of its commands away.
    fs::remove_file(place.at("loomd")).unwrap();

    let (_, said, _) = place.apply(&[]);

    assert!(said.contains(" again, because one of its commands is gone\n"), "{said}");
    assert!(place.at("loomd").exists());

    // With an exact version that is there, nobody is asked.
    fs::remove_dir_all(place.path("hosts")).unwrap();

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!((code, &*plan), (0, "Nothing to change.\n"));

    let (code, said, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("remove Loom 1.4.0, which Keela installed"), "{said}");

    assert!(
        said.contains("✓ Took the setup `main` away from Loom, with 1 removed in ")
            && said.contains(".\n1 program removed.\n"),
        "{said}"
    );

    assert!(!place.at("loom").exists() && !place.at("loomd").exists());
    assert_eq!(place.kept(), [""; 0]);
}

#[test]
fn a_script_says_that_it_installs() {
    let place = Place::new("install-script", &["1.4.0"]);
    let (code, _, errors) = place.run(&["apply", "--home", "--yes", "--allow"]);

    assert_ne!(code, 0);
    assert!(errors.contains("add `--install` if it is right"), "{errors}");
    assert!(!place.at("loom").exists() && !place.path(".cache/.loom").exists());

    let (code, _, errors) = place.run(&["plan"]);

    assert_ne!(code, 0);
    assert!(errors.contains("so it only works with `--home`"), "{errors}");
}

#[test]
fn the_newest_version_comes_again_and_an_exact_one_goes_back() {
    let place = Place::new("install-newest", &["1.4.0", "1.5.0"]);

    place.wants("latest");

    let (code, said, errors) = place.apply(&[]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("install Loom 1.5.0, the latest, as "), "{said}");
    assert_eq!(place.run(&["plan", "--home", "--check"]).0, 0);

    // A saved plan keeps the number that somebody saw.
    place.publish("1.6.0", "1.6.0");

    let (_, plan, _) = place.run(&["plan", "--home", "--output", "new.plan"]);

    assert!(plan.contains("~ install Loom 1.6.0, the latest, as "), "{plan}");
    assert!(plan.contains(", in the place of 1.5.0\n"), "{plan}");

    place.publish("1.7.0", "1.7.0");

    let (code, _, errors) = place.run(&["apply", "--plan", "new.plan", "--install"]);

    assert_eq!(code, 0, "{errors}");
    assert_eq!(place.says(), "loom 1.6.0 (made up)");
    assert_eq!(place.kept(), ["1.5.0", "1.6.0"], "the one before can still run");

    place.wants("1.4.0");

    assert_eq!(place.apply(&[]).0, 0);
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
    assert_eq!(place.kept(), ["1.4.0", "1.6.0"]);
}

#[test]
fn nothing_changes_when_a_program_does_not_arrive_as_it_should() {
    let place = Place::new("install-broken", &["1.3.0", "1.4.0"]);

    place.wants("1.3.0");

    assert_eq!(place.apply(&[]).0, 0);

    let fails = |why: &str| {
        place.wants("1.4.0");
        fs::write(place.path("main.keela"), SETUP.replace("Weave", "Knit")).unwrap();

        let (code, _, errors) = place.apply(&[]);

        assert_ne!(code, 0);
        assert!(errors.contains(why), "{errors}");
        assert_eq!(place.says(), "loom 1.3.0 (made up)");
        assert_eq!(place.0.read(".cache/.loom/pattern.txt"), "Weave");
        assert_eq!(place.kept(), ["1.3.0"]);
    };

    place.publish("1.4.0", "1.4.1");

    fails(
        "the program that came says another version of itself: 1.4.1. Nothing was changed, no settings either",
    );

    let sums = place.path("hosts/loom.example/1.4.0/SHA256SUMS");
    let text = fs::read_to_string(&sums).unwrap();

    let wrong: String =
        text.lines().map(|line| format!("{}{}\n", "0".repeat(64), &line[64..])).collect();

    fs::write(&sums, wrong).unwrap();
    fails("does not have the SHA-256 that its release names");

    fs::remove_dir_all(place.path("hosts/loom.example/1.4.0")).unwrap();
    fails("`loom.example` has no version 1.4.0");

    fs::remove_dir_all(place.path("hosts")).unwrap();
    fails("Cannot install Loom: nobody answers");
}

#[test]
fn a_version_is_whole_and_not_too_old() {
    let place = Place::new("install-version", &["1.4.0"]);

    for (version, why) in [
        ("1.4", "Write all three numbers, as in \"1.4.0\", or \"latest\""),
        (">=1.4.0", "`version` cannot be \">=1.4.0\""),
        ("1.1.0", "Write \"1.2.0\" or a newer one"),
    ] {
        place.wants(version);

        let (code, said, errors) = place.run(&["check"]);

        assert_eq!(code, 1, "{said}");
        assert!(format!("{said}{errors}").contains(why), "{said}{errors}");
    }
}

#[test]
fn two_setups_share_a_program_until_none_wants_it() {
    let place = Place::new("install-shared", &["1.4.0"]);

    let other = SETUP.replace("machine", "other").replace("instructions = \"Weave\"", "");

    fs::write(place.path("other.keela"), other).unwrap();

    assert_eq!(place.apply(&[]).0, 0);

    let (code, said, errors) = place.apply(&["other.keela"]);

    assert_eq!(code, 0, "{said}{errors}");
    assert_eq!(place.run(&["remove", "--home", "--yes"]).0, 0);
    assert_eq!(place.says(), "loom 1.4.0 (made up)");

    let (code, said, errors) = place.run(&["remove", "other.keela", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("1 program removed."), "{said}");
    assert!(!place.at("loom").exists());
}

#[cfg(unix)]
#[test]
fn a_program_of_somebody_else_moves_only_with_a_word_about_it() {
    let place = Place::new("install-takeover", &["1.4.0"]);

    put(&place.at("loom"), "1.3.0");

    let (_, plan, _) = place.run(&["plan", "--home"]);
    let at = shown(&place.at("loom"));

    assert!(plan.contains(", in the place of 1.3.0\n"), "{plan}");

    assert!(
        plan.contains(&format!(
            "Warning: {at} is there already, and Keela did not install it. It moves aside"
        )),
        "{plan}"
    );

    let (code, _, errors) = place.apply(&[]);

    assert_ne!(code, 0);
    assert!(errors.contains("add `--replace loom`"), "{errors}");
    assert_eq!(place.says(), "loom 1.3.0");

    let (code, _, errors) = place.apply(&["--replace", "loom"]);

    assert_eq!(code, 0, "{errors}");
    assert_eq!(place.says(), "loom 1.4.0 (made up)");

    // The same script works again.

    assert_eq!(place.apply(&["--replace", "loom"]).0, 0);

    let (code, said, _) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0);
    assert!(said.contains(&format!("{at} comes back, as it was before\n")), "{said}");
    assert_eq!(place.says(), "loom 1.3.0");
    assert_eq!(place.kept(), [""; 0]);
}

#[cfg(unix)]
#[test]
fn a_program_elsewhere_stays_and_the_first_one_counts() {
    let place = Place::new("install-elsewhere", &["1.4.0"]);

    // The right version is good enough, whoever installed it.
    put(&place.path("bin/loom"), "1.4.0");

    let (_, plan, _) = place.run(&["plan", "--home"]);

    assert!(plan.contains("Keela did not install it, so it stays as it is"), "{plan}");

    assert_eq!(place.apply(&[]).0, 0);
    assert!(!place.at("loom").exists());

    put(&place.path("bin/loom"), "1.3.0");

    let (_, plan, _) = place.run(&["plan", "--home"]);

    assert!(
        plan.contains(&format!("Keela did not install {}.", shown(&place.path("bin/loom")))),
        "{plan}"
    );

    let mut command = place.command(&["plan", "--home"]);
    let folders = ["bin", ".cache/.local/bin"].map(|folder| place.path(folder));

    command.env("PATH", std::env::join_paths(folders).unwrap());

    let (code, _, errors) = said(command);

    assert_ne!(code, 0);
    assert!(errors.contains("comes first in the folders of `PATH`"), "{errors}");

    assert_eq!(place.apply(&["--replace", "loom"]).0, 0);
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
    assert!(place.path("bin/loom").exists());
}

#[test]
fn somebody_hears_that_the_folder_is_not_in_the_path() {
    let place = Place::new("install-path", &["1.4.0"]);
    let mut command = place.command(&["apply", "--home", "--yes", "--install"]);

    command.env("PATH", std::env::join_paths([place.path("bin")]).unwrap());

    let (code, said, errors) = said(command);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("is not in `PATH`"), "{said}");
}

/// Whoever only reads the first question does not install anything yet.
#[cfg(target_os = "linux")]
#[test]
fn a_program_has_a_question_of_its_own() {
    let place = Place::new("install-question", &["1.4.0"]);

    let asked = |typed: &str| {
        super::command_in_terminal(place.command(&["apply", "--home"]), typed).replace('\r', "")
    };

    let no = asked("y\nn\n");

    assert!(no.contains("─ Loom 1.4.0, from loom.example\n\nThey run with your rights.\n\nInstall 1 program? [y/N]"), "{no}");
    assert!(no.contains("Nothing was changed, because you did not agree to install"), "{no}");
    assert!(!place.at("loom").exists());

    let yes = asked("y\ny\n");

    assert!(yes.contains("Downloading Loom 1.4.0: "), "{yes}");
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
}

/// Keela can be stopped right after it wrote down what it does.
#[cfg(unix)]
#[test]
fn an_update_that_was_stopped_loses_no_program_of_somebody_else() {
    let place = Place::new("install-stopped", &["1.4.0", "1.5.0"]);
    let at = place.at("loom");

    put(&at, "1.3.0");

    assert_eq!(place.apply(&["--replace", "loom"]).0, 0);

    let before = fs::read_link(&at).unwrap();

    place.wants("1.5.0");

    assert_eq!(place.apply(&[]).0, 0);

    // As if the last step did not happen.
    let old = before.ancestors().nth(2).unwrap();

    fs::create_dir_all(old.join("bin")).unwrap();
    fs::copy(fs::read_link(&at).unwrap(), &before).unwrap();
    fs::write(old.join("version"), "1.4.0").unwrap();
    fs::remove_file(&at).unwrap();
    std::os::unix::fs::symlink(&before, &at).unwrap();

    let (code, plan, _) = place.run(&["plan", "--home"]);

    assert_eq!(code, 0);
    assert!(plan.contains(", in the place of 1.4.0\n"), "{plan}");
    assert!(!plan.contains("Warning"), "it is one of Keela: {plan}");

    let (code, said, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("comes back, as it was before"), "{said}");
    assert_eq!(place.says(), "loom 1.3.0");
    assert_eq!(place.kept(), [""; 0]);
}

#[cfg(unix)]
#[test]
fn each_program_that_moved_aside_is_still_named() {
    let place = Place::new("install-twice", &["1.4.0"]);
    let at = place.at("loom");

    for version in ["1.2.0", "1.3.0"] {
        // The script of the vendor puts its own one there.
        let _ = fs::remove_file(&at);

        put(&at, version);

        assert_eq!(place.apply(&["--replace", "loom"]).0, 0);
    }

    let (code, said, _) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0);
    assert_eq!(place.says(), "loom 1.3.0");

    let aside = place.path(".cache/.local/bin/.keela/loom/loom");

    assert!(said.contains(&format!("An older one of yours stays at {}", shown(&aside))), "{said}");
    assert!(aside.exists());
}

/// Whoever could write there could otherwise have Keela delete a folder of the user.
#[test]
fn a_made_up_note_leads_nowhere_else() {
    let place = Place::new("install-forged", &["1.4.0"]);

    assert_eq!(place.apply(&[]).0, 0);

    let note = [".cache/keela", ".cache/Library/Application Support/keela"]
        .map(|folder| place.path(folder).join("state/programs.json"))
        .into_iter()
        .find(|path| path.exists())
        .unwrap();

    let text = fs::read_to_string(&note).unwrap();
    let mine = place.path("mine");

    fs::create_dir(&mine).unwrap();

    let forge = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();

        change(&mut value["programs"]);
        fs::write(&note, value.to_string()).unwrap();

        let (code, _, errors) = place.run(&["remove", "--home", "--yes"]);

        assert_ne!(code, 0);
        assert!(errors.contains("is damaged or of another Keela"), "{errors}");
        assert!(mine.exists() && place.at("loom").exists());
    };

    forge(&|programs| programs["loom"]["folder"] = mine.to_str().unwrap().into());

    forge(&|programs| {
        let folder = format!("{}/..", programs["loom"]["folder"].as_str().unwrap());

        programs["loom"]["folder"] = folder.into();
    });

    forge(&|programs| {
        let mut program = programs["loom"].take();

        program["folder"] = mine.to_str().unwrap().into();
        *programs = serde_json::json!({ (place.0.0.to_str().unwrap()): program });
    });

    forge(&|programs| {
        programs["loom"]["aside"] = serde_json::json!({ (mine.to_str().unwrap()): [] });
    });
}

#[test]
fn a_changed_plan_brings_no_version_that_the_setup_does_not_name() {
    let place = Place::new("install-steered", &["1.3.0", "1.4.0"]);

    assert_eq!(place.run(&["plan", "--home", "--output", "one.plan"]).0, 0);

    let sums = |version: &str| {
        let sums = place.0.read(&format!("hosts/loom.example/{version}/SHA256SUMS"));

        sums[..64].to_owned()
    };

    let plan = place.0.read("one.plan").replace("1.4.0", "1.3.0");

    fs::write(place.path("one.plan"), plan.replace(&sums("1.4.0"), &sums("1.3.0"))).unwrap();

    let (code, _, errors) = place.run(&["apply", "--plan", "one.plan", "--install"]);

    assert_ne!(code, 0);
    assert!(errors.contains("A program to install or to remove is different"), "{errors}");
    assert!(!place.at("loom").exists());
}

#[test]
fn a_target_that_the_setup_no_longer_names_loses_its_program() {
    let place = Place::new("install-dropped", &["1.4.0"]);

    assert_eq!(place.apply(&[]).0, 0);

    fs::write(place.path("main.keela"), "pub setup machine { instructions = \"Weave\" }\n")
        .unwrap();

    let (code, _, errors) = place.run(&["apply", "--home", "--yes", "--files-only"]);

    assert_eq!(code, 0, "{errors}");
    assert!(place.at("loom").exists(), "only files change then");

    let (code, said, errors) = place.run(&["apply", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("1 program removed."), "{said}");
    assert!(!place.at("loom").exists());
}

/// It keeps its settings itself, and goes to another version only by itself.
const TILL: &str = "pub agent clerk {
  targets = [till]
  instructions = \"a=1\\nb=2\\n\"
}

pub setup shop {
  targets = [till]
  till { version = \"1.4.0\" }
}
";

impl Place {
    fn till(name: &str, versions: &[&str]) -> Self {
        Self::with("till", TILL, name, versions)
    }

    /// Something below the folder where Keela has its programs.
    fn installed(&self, path: &str) -> PathBuf {
        let folders = [".cache/keela", ".cache/Library/Application Support/keela"];
        let mut paths = folders.into_iter().map(|of| self.path(of).join("programs").join(path));

        paths.find(|path| path.exists()).expect("Keela installed it")
    }

    /// Takes the program itself out of each of its folders.
    fn break_program(&self, name: &str) {
        for folder in fs::read_dir(self.installed(name)).unwrap() {
            let _ = fs::remove_file(folder.unwrap().path().join("bin").join(program(name)));
        }
    }

    /// Writes a file into the home of the program.
    fn tell(&self, name: &str, text: &str) {
        fs::create_dir_all(self.path(".cache/till")).unwrap();
        fs::write(self.path(".cache/till").join(name), text).unwrap();
    }
}

#[test]
fn a_program_takes_its_file_right_after_it_came() {
    let place = Place::till("install-takes", &["1.4.0"]);
    let (code, plan, errors) = place.run(&["plan", "--home"]);

    assert_eq!(code, 0, "{errors}");

    for line in [
        "▌ What Till Does Then\n├─ It is 1.4.0, once that is installed\n",
        "─ It takes till.txt, unless it finds settings from before\n",
        " take ",
    ] {
        assert!(plan.contains(line), "{line}: {plan}");
    }

    assert!(!place.path(".cache/till").exists(), "nobody asked it anything");

    // The folder of the commands is not in `PATH`, and Keela still finds what it just put there.
    let mut command = place.command(&["apply", "--home", "--yes", "--allow", "--install"]);

    command.env("PATH", std::env::join_paths([place.path("bin")]).unwrap());

    let (code, text, errors) = said(command);

    assert_eq!(code, 0, "{errors}");
    assert!(text.contains("Till has till.txt now."), "{text}");
    assert_eq!(place.0.read(".cache/till/settings"), "a=1\nb=2\n");

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!((code, &*plan), (0, "Nothing to change.\n"));
}

#[test]
fn a_program_that_comes_back_to_its_settings_keeps_them() {
    let place = Place::till("install-settings", &["1.4.0"]);

    place.tell("settings", "a=7\n");

    let (code, said, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("it found settings from before"), "{said}");
    assert_eq!(place.0.read(".cache/till/settings"), "a=7\n");

    // Now it can say what it has, and the plan shows it.
    let (_, plan, _) = place.run(&["plan", "--home"]);

    assert!(
        plan.contains("This takes over: till.txt takes the place of all its settings"),
        "{plan}"
    );
}

#[test]
fn a_file_that_the_new_program_refuses_is_not_written() {
    let place = Place::till("install-refused", &["1.4.0"]);

    fs::write(place.path("main.keela"), TILL.replace("a=1", "bad=1")).unwrap();

    let (code, _, errors) = place.apply(&["--allow"]);

    assert_ne!(code, 0);
    assert!(errors.contains("The programs are installed, but Till refuses till.txt"), "{errors}");
    assert!(!place.path(".cache/till.txt").exists());
}

#[test]
fn a_program_that_updates_itself_is_only_installed_where_none_is() {
    let place = Place::till("install-itself", &["1.4.0", "1.5.0"]);

    assert_eq!(place.apply(&["--allow"]).0, 0);

    fs::write(place.path("main.keela"), TILL.replace("1.4.0", "1.5.0")).unwrap();

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!(code, 4, "somebody has to do something");
    assert!(plan.contains("Till 1.4.0 is at "), "{plan}");
    assert!(plan.contains("and this setup wants 1.5.0."), "{plan}");
    assert!(plan.contains("Run `till renew 1.5.0`, or write the version that is here"), "{plan}");
    assert!(plan.ends_with("Nothing that Keela can change.\n"), "{plan}");

    let (code, _, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");

    // It did what it says, in its own folder.
    fs::write(place.installed("till/1.4.0/version"), "1.5.0").unwrap();

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!((code, &*plan), (0, "Nothing to change.\n"));
}

#[test]
fn a_program_that_runs_does_not_go_away() {
    let place = Place::till("install-runs", &["1.4.0"]);

    assert_eq!(place.apply(&["--allow"]).0, 0);

    place.tell("running", "");

    let (code, _, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_ne!(code, 0);
    assert!(errors.contains("Till runs, and its program would go away. Stop it first"), "{errors}");
    assert!(place.at("till").exists() && place.path(".cache/till.txt").exists());

    fs::remove_file(place.path(".cache/till/running")).unwrap();

    let (code, said, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("remove Till 1.4.0, which Keela installed"), "{said}");
    assert!(!place.at("till").exists());
    assert!(place.path(".cache/till/settings").exists(), "its settings are its own");
}

/// Whoever takes the name while the program comes was not in the plan.
#[test]
fn only_the_program_of_the_plan_gets_the_file() {
    let place = Place::till("install-other", &["1.4.0"]);
    let rival = place.path("bin").join(program("till"));

    fs::create_dir_all(place.path("bin")).unwrap();
    place.tell("rival", rival.to_str().unwrap());

    let mut command = place.command(&["apply", "--home", "--yes", "--allow", "--install"]);
    let folders = ["bin", ".cache/.local/bin"].map(|folder| place.path(folder));

    command.env("PATH", std::env::join_paths(folders).unwrap());

    let (code, _, errors) = said(command);

    assert_ne!(code, 0);
    assert!(rival.exists());
    assert!(errors.contains("which this plan did not show. Remove that one, or put "), "{errors}");
    assert!(!place.path(".cache/till/settings").exists());
}

#[test]
fn a_program_with_a_folder_of_its_own_does_not_go_away_while_it_runs() {
    let place = Place::till("install-runs-elsewhere", &["1.4.0"]);
    let own = place.path("own");

    // Keela gives it nothing then, and still has to know where it is.
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("settings"), "a=7\n").unwrap();

    let setup = TILL.replace(
        "till { version = \"1.4.0\" }",
        &format!("till {{\n    version = \"1.4.0\"\n    home = {:?}\n  }}", own.to_str().unwrap()),
    );

    fs::write(place.path("main.keela"), setup).unwrap();

    let (code, _, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");

    fs::write(own.join("running"), "").unwrap();

    let (code, _, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_ne!(code, 0);
    assert!(errors.contains("Till runs, and its program would go away."), "{errors}");
    assert!(place.at("till").exists());
}

#[test]
fn a_program_that_updates_itself_comes_back_when_a_part_of_it_is_gone() {
    let place = Place::till("install-parts", &["1.4.0"]);

    assert_eq!(place.apply(&["--allow"]).0, 0);

    let whole = place.0.read(".cache/till/settings");

    place.break_program("till");

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!(code, 4);
    assert!(plan.contains("If it was newer than 1.4.0, write that version"), "{plan}");

    let (code, said, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("1 program installed."), "{said}");
    assert!(!said.contains("settings from before in"), "{said}");
    assert_eq!(place.0.read(".cache/till/settings"), whole);

    let (code, plan, _) = place.run(&["plan", "--home", "--check"]);

    assert_eq!((code, &*plan), (0, "Nothing to change.\n"));

    // What somebody changed there since then is no reason to be silent.
    place.tell("settings", "a=9\nb=2\n");
    place.break_program("till");

    let (code, said, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("it found settings from before in"), "{said}");
    assert_eq!(place.0.read(".cache/till/settings"), "a=9\nb=2\n");

    // Nobody can ask a broken one whether it runs, and it still has to be possible to remove it.
    place.break_program("till");

    let (code, said, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("Keela cannot see whether Till runs: `till` is gone."), "{said}");
}

/// On Windows the script of the command is still there, and does nothing but fail.
#[test]
fn a_setup_that_installs_nothing_gets_its_file_also_when_the_program_is_gone() {
    let place = Place::till("install-gone", &["1.4.0"]);

    assert_eq!(place.apply(&["--allow"]).0, 0);

    place.break_program("till");

    let setup = TILL.replace("\n  till { version = \"1.4.0\" }", "").replace("a=1", "a=5");

    fs::write(place.path("main.keela"), setup).unwrap();

    let (code, said, errors) = place.run(&["apply", "--home", "--yes", "--allow"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("there is no program `till`"), "{said}");
    assert_eq!(place.0.read(".cache/till.txt"), "a=5\nb=2\n");
}

/// A daemon from before can still run, and nobody has seen that it would begin again.
#[test]
fn a_program_that_runs_already_when_it_comes_gets_nothing() {
    let place = Place::till("install-runs-already", &["1.4.0"]);

    place.tell("running", "");

    let (code, said, errors) = place.apply(&["--allow"]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("it runs already, which this plan did not show"), "{said}");

    let home = |name: &str| place.path(".cache/till").join(name).exists();

    assert!(!home("settings") && !home("restarted"));
}

/// Whoever agreed at the prompt has read the plan before, and not what came out of it.
#[cfg(target_os = "linux")]
#[test]
fn somebody_at_a_terminal_hears_that_the_file_was_not_taken() {
    let place = Place::till("install-late", &["1.4.0"]);

    place.tell("settings", "a=7\n");

    let said = super::command_in_terminal(place.command(&["apply", "--home"]), "y\ny\n");

    assert!(said.contains("it found settings from before"), "{said}");
    assert_eq!(place.0.read(".cache/till/settings"), "a=7\n");
}

const GEMINI: &str = "pub setup machine {
  targets = [gemini_cli]
  gemini_cli { version = \"0.74.1\" }
}
";

/// A computer with a made-up Node.js of this version, which runs each script as if it were the real one.
fn with_node(name: &str, version: &str) -> Place {
    let place = Place(Folder::new(name, &[("main.keela", GEMINI)]));

    let (file, text) = if cfg!(windows) {
        ("node.cmd", format!("@if \"%1\"==\"--version\" (echo v{version}) else (echo 0.74.1)\r\n"))
    } else {
        ("node", format!("#!/bin/sh\n[ \"$1\" = --version ] && echo v{version} || echo 0.74.1\n"))
    };

    let node = place.path("bin").join(file);

    fs::create_dir_all(node.parent().unwrap()).unwrap();
    fs::write(&node, text).unwrap();

    #[cfg(unix)]
    fs::set_permissions(&node, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let mut whole = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));

    whole.start_file("gemini.js", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut whole, b"#!/usr/bin/env node\n").unwrap();

    let whole = whole.finish().unwrap().into_inner();
    let hosts = place.path("hosts");
    let releases = hosts.join("github.com/google-gemini/gemini-cli/releases/download/v0.74.1");
    let about = hosts.join("api.github.com/repos/google-gemini/gemini-cli/releases/tags");

    let said = format!(
        r#"{{"assets":[{{"name":"gemini-cli-bundle.zip","digest":"sha256:{}"}}]}}"#,
        checksum(&whole)
    );

    fs::create_dir_all(&releases).unwrap();
    fs::create_dir_all(&about).unwrap();
    fs::write(releases.join("gemini-cli-bundle.zip"), whole).unwrap();
    fs::write(about.join("v0.74.1"), said).unwrap();

    let plugin = built("keela-plugin-gemini-cli");
    let (code, said, errors) = place.run(&["target", "add", plugin.to_str().unwrap(), "--allow"]);

    assert_eq!(code, 0, "{said}{errors}");
    assert!(said.contains("Lets Keela run `node --version`"), "{said}");

    place
}

#[test]
fn a_script_comes_only_where_its_node_is() {
    let place = with_node("install-node-old", "18.20.4");
    let (code, _, errors) = place.run(&["plan", "--home"]);

    assert_ne!(code, 0);
    assert!(errors.contains("it needs Node.js 20.0.0 or newer, and "), "{errors}");
    assert!(errors.contains(" is 18.20.4. Install a newer one first"), "{errors}");

    let mut without = place.command(&["plan", "--home"]);

    without.env("PATH", place.path("nothing"));

    let (code, _, errors) = said(without);

    assert_ne!(code, 0);
    assert!(errors.contains("there is no `node` in the folders of `PATH`"), "{errors}");
}

#[test]
fn a_node_that_fails_is_named_with_what_is_needed() {
    let place = with_node("install-node-broken", "22.0.0");

    let (file, text) = if cfg!(windows) {
        ("node.cmd", "@exit /b 3\r\n")
    } else {
        ("node", "#!/bin/sh\nexit 3\n")
    };

    fs::write(place.path("bin").join(file), text).unwrap();

    let (code, _, errors) = place.run(&["plan", "--home"]);

    assert_ne!(code, 0);
    assert!(errors.contains("it needs Node.js 20.0.0 or newer, and "), "{errors}");
    assert!(errors.contains("`node` ended with 3"), "{errors}");
    assert!(errors.contains("Try `node --version`"), "{errors}");
}

/// A project can have a program with the name of Node.js, and nobody agreed to run that.
#[cfg(windows)]
#[test]
fn a_script_never_runs_the_node_of_a_project() {
    let place = with_node("install-node-project", "22.0.0");
    let (code, _, errors) = place.apply(&[]);

    assert_eq!(code, 0, "{errors}");

    let project = place.path("project");

    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("node.cmd"), "@echo of the project\r\n").unwrap();

    let call = |path: std::ffi::OsString| {
        let mut call = Command::new(place.at("gemini"));

        call.args(["--model", "a b"])
            .current_dir(&project)
            .env("LOCALAPPDATA", place.path(".cache"))
            .env("PATH", path)
            .env_remove("NoDefaultCurrentDirectoryInExePath");

        said(call)
    };

    let system = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32");
    let mut folders = std::ffi::OsString::from(".;;");

    // Some computers have a part without a folder in it, or one that is no whole path.
    folders.push(std::env::join_paths([place.path("bin"), system.clone()]).unwrap());

    assert_eq!(call(folders).1.trim(), "0.74.1");

    let (code, text, errors) = call(system.into_os_string());

    assert_eq!((code, &*text), (1, ""), "{errors}");
    assert!(errors.contains("There is no Node.js in the folders of PATH"), "{errors}");
}

#[test]
fn a_script_is_a_command_like_any_other() {
    let place = with_node("install-node", "22.0.0");
    let (code, said, errors) = place.apply(&[]);

    assert_eq!(code, 0, "{said}{errors}");
    assert!(said.contains("1 program installed."), "{said}");
    assert!(said.contains("It runs with Node.js, which is "), "{said}");
    assert!(place.at("gemini").exists());

    let settings = place.0.read(".cache/.gemini/settings.json");

    assert!(settings.contains("\"enableAutoUpdate\": false"), "{settings}");

    // It is asked for its version by its command now.
    let (code, said, errors) = place.run(&["plan", "--home", "--check"]);

    assert_eq!((code, &*said), (0, "Nothing to change.\n"), "{errors}");

    let (code, _, errors) = place.run(&["remove", "--home", "--yes"]);

    assert_eq!(code, 0, "{errors}");
    assert!(!place.at("gemini").exists());
}
