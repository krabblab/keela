//! What Keela does with a program that a setup wants with `version`. The program, its plugin, and its host are made up.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::{Compression, write::GzEncoder};
use keela_host::checksum;

use super::Folder;
use super::programs::{built, slashes};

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
        let place = Self(Folder::new(name, &[("main.keela", SETUP)]));

        for version in versions {
            place.publish(version, version);
        }

        let (code, said, errors) =
            place.run(&["target", "add", built("keela-loom").to_str().unwrap(), "--allow"]);

        assert_eq!(code, 0, "{said}{errors}");

        place
    }

    /// Puts a version on the host. Its program says `says`.
    fn publish(&self, version: &str, says: &str) {
        let mut whole = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));

        let mut add = |name: &str, text: &[u8]| {
            let mut header = tar::Header::new_ustar();

            header.set_size(text.len() as u64);
            header.set_mode(0o755);
            whole.append_data(&mut header, format!("loom-{version}/{name}"), text).unwrap();
        };

        let program = fs::read(built("keela-loom")).unwrap();

        add(&format!("bin/loom{}", std::env::consts::EXE_SUFFIX), &program);
        add(&format!("bin/loomd{}", std::env::consts::EXE_SUFFIX), b"nobody starts it here");
        add("version", says.as_bytes());

        let whole = whole.into_inner().unwrap().finish().unwrap();
        let folder = self.path("hosts/loom.example").join(version);

        fs::create_dir_all(&folder).unwrap();

        let mut sums = String::new();

        for system in ["linux", "musl", "macos", "windows"] {
            let name = format!("loom-{system}-{}.tar.gz", std::env::consts::ARCH);

            fs::write(folder.join(&name), &whole).unwrap();
            sums += &format!("{}  {name}\n", checksum(&whole));
        }

        fs::write(folder.join("SHA256SUMS"), sums).unwrap();
        fs::write(self.path("hosts/loom.example/latest"), format!("{version}\n")).unwrap();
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
    assert!(plan.contains(&format!("  + install Loom 1.4.0 as {at}\n")), "{plan}");
    assert!(plan.contains("From loom.example, with the SHA-256"), "{plan}");
    assert!(plan.contains("You call it with `loom` and `loomd`."), "{plan}");
    assert!(plan.contains("1 program to install. 1 to add"), "{plan}");
    assert_eq!(place.run(&["plan", "--home", "--check"]).0, 4);
    assert!(!place.at("loom").exists(), "a plan only looks");

    let (code, said, errors) = place.apply(&[]);

    assert_eq!(code, 0, "{errors}");
    assert!(said.contains("1 program installed. Done: 1 added"), "{said}");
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
    assert!(said.contains("1 program removed. Done: 0 added, 0 changed, 1 removed."), "{said}");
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
    assert_eq!(place.kept(), ["1.6.0"], "the older one is gone");

    place.wants("1.4.0");

    assert_eq!(place.apply(&[]).0, 0);
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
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
    fails("cannot install Loom: nobody answers");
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
    assert!(said.contains(&format!("{at} comes back, as it was before.")), "{said}");
    assert_eq!(place.says(), "loom 1.3.0");
    assert_eq!(place.kept(), [""; 0]);
}

#[cfg(unix)]
#[test]
fn a_program_elsewhere_stays_and_the_first_one_counts() {
    let place = Place::new("install-elsewhere", &["1.4.0"]);

    // The right version is good enough, whoever installed it.
    put(&place.path("bin/loom"), "1.4.0");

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

    assert!(no.contains("Loom 1.4.0, from loom.example\nInstall 1 program? [y/N]"), "{no}");
    assert!(no.contains("nothing was changed, because you did not agree to install"), "{no}");
    assert!(!place.at("loom").exists());

    let yes = asked("y\ny\n");

    assert!(yes.contains("Downloading Loom 1.4.0: "), "{yes}");
    assert_eq!(place.says(), "loom 1.4.0 (made up)");
}
