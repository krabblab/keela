//! Installing target plugins, and what happens when somebody changes one.

use std::fs;
use std::path::{Path, PathBuf};

use keela_host::{Candidate, Installed, Targets, TargetsError};
use keela_target::Description;

/// A folder that goes away again, with the plugins of nobody.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("targets-{name}"));
        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();

        Self(folder)
    }

    fn targets(&self) -> Targets {
        Targets::in_folder(self.0.join("targets"))
    }

    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.0.join("targets")).into_iter().flatten().flatten();

        let mut names: Vec<_> =
            entries.map(|entry| entry.file_name().into_string().unwrap()).collect();

        names.retain(|name| name != ".lock");
        names.sort();
        names
    }

    fn install(&self) -> Installed {
        self.targets().install(&paper(), never).unwrap().0
    }

    fn record(&self) -> PathBuf {
        self.0.join("targets/paper.json")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// For where nobody should be asked.
fn never(_: &Description, _: &Description) -> bool {
    panic!("nothing is replaced here")
}

fn paper() -> Candidate {
    Candidate::read(Path::new(env!("CARGO_BIN_EXE_keela-paper"))).unwrap()
}

#[test]
fn a_plugin_is_kept_as_it_was_trusted() {
    let home = Home::new("kept");
    let targets = home.targets();

    assert_eq!(targets.list().unwrap(), []);
    assert_eq!(home.files(), [""; 0], "looking makes no folder");

    let (installed, before) = targets.install(&paper(), never).unwrap();

    assert_eq!(installed.description.name, "paper");
    assert_eq!(before, None);
    assert_eq!(targets.list().unwrap(), std::slice::from_ref(&installed));
    assert_eq!(targets.plugin(&installed).unwrap().describe().unwrap(), installed.description);

    // The same one again changes nothing.

    assert_eq!(targets.install(&paper(), never).unwrap(), (installed, None));
    assert_eq!(home.files().len(), 2);

    assert_eq!(targets.remove("other").unwrap(), None);
    assert_eq!(targets.remove("../targets/paper").unwrap(), None);
    assert_eq!(targets.remove("paper").unwrap().as_deref(), Some("Paper"));
    assert_eq!(home.files(), [""; 0]);
}

#[test]
fn a_program_that_is_no_plugin_leaves_nothing() {
    let home = Home::new("none");
    let file = home.0.join("text");

    fs::write(&file, "nothing that runs").unwrap();

    let candidate = Candidate::read(&file).unwrap();

    assert!(matches!(home.targets().install(&candidate, never), Err(TargetsError::Plugin(_))));
    assert_eq!(home.files(), [""; 0]);

    // One that is there already stays.
    home.install();

    assert!(home.targets().install(&candidate, never).is_err());
    assert_eq!(home.files().len(), 2);
    assert!(matches!(Candidate::read(&home.0.join("gone")), Err(TargetsError::File { .. })));
}

#[test]
fn a_changed_program_never_runs() {
    let home = Home::new("changed");
    let installed = home.install();
    let program = home.files().into_iter().find(|name| name.starts_with(&installed.sha256));
    let program = home.0.join("targets").join(program.unwrap());

    let mut bytes = fs::read(&program).unwrap();

    bytes.push(0);
    fs::write(&program, bytes).unwrap();

    let error = home.targets().plugin(&installed).unwrap_err();

    assert!(error.to_string().contains("is not what you installed any more"), "{error}");

    // Installing it again brings the right one back.
    home.install();

    assert!(home.targets().plugin(&installed).is_ok());
}

#[test]
fn a_record_is_read_as_if_a_stranger_wrote_it() {
    let home = Home::new("record");

    home.install();

    let sound = fs::read_to_string(home.record()).unwrap();

    for (from, to) in [
        ("\"name\": \"paper\"", "\"name\": \"../paper\""),
        ("\"name\": \"paper\"", "\"name\": \"desk\""),
        ("\"sha256\": \"", "\"sha256\": \"../"),
        ("\"path\": \".paper/\"", "\"path\": \"../\""),
        ("\"from\":", "\"new\": 1, \"from\":"),
        ("{", ""),
    ] {
        assert!(sound.contains(from), "{from}");

        fs::write(home.record(), sound.replacen(from, to, 1)).unwrap();

        assert!(matches!(home.targets().list(), Err(TargetsError::Damaged(_))), "{to}");
    }

    // An earlier Keela would call it damaged, so the number says that it is only later.

    assert!(sound.contains("\"version\": 2,"), "{sound}");

    // The record of an earlier Keela has less, and stays good.
    let mut earlier: serde_json::Value = serde_json::from_str(&sound).unwrap();

    earlier["version"] = 1.into();

    for field in ["hiding", "programs", "takes"] {
        earlier["description"].as_object_mut().unwrap().remove(field).unwrap();
    }

    fs::write(home.record(), earlier.to_string()).unwrap();

    assert_eq!(home.targets().list().unwrap()[0].description.programs, [""; 0]);

    fs::write(home.record(), "{\"version\": 3, \"later\": true}").unwrap();

    assert!(matches!(home.targets().list(), Err(TargetsError::Later(_))));

    // It could know something that this one would lose.

    assert!(matches!(home.targets().install(&paper(), never), Err(TargetsError::Later(_))));

    // The way out is what the error says.

    assert_eq!(home.targets().remove("paper").unwrap().as_deref(), Some("paper"));

    fs::write(home.record(), "{").unwrap();
    home.install();

    assert_eq!(home.targets().list().unwrap().len(), 1);
}

#[test]
fn a_damaged_plugin_is_removed_alone() {
    let home = Home::new("alone");
    let targets = home.targets();
    let installed = home.install();

    fs::copy(home.record(), home.0.join("targets/paper.old.json")).unwrap();
    fs::create_dir(home.0.join("targets/folder.json")).unwrap();

    assert!(matches!(targets.list(), Err(TargetsError::Damaged(_))));

    let (usable, wrong) = targets.usable();

    assert_eq!(usable, std::slice::from_ref(&installed));
    assert!(matches!(wrong, Some(TargetsError::Damaged(_))));

    targets.remove("paper.old").unwrap().unwrap();

    assert_eq!(targets.list().unwrap(), [installed]);
}

#[test]
fn nothing_stays_that_nobody_finished() {
    let home = Home::new("part");

    home.install();

    let folder = home.0.join("targets");

    fs::write(folder.join("desk.1.part"), "{").unwrap();
    fs::write(folder.join(format!("{}.1.part", "a".repeat(64))), "").unwrap();
    home.install();

    assert_eq!(home.files().len(), 2);
}

#[cfg(unix)]
#[test]
fn a_folder_that_others_can_change_is_not_trusted() {
    use std::os::unix::fs::PermissionsExt;

    let home = Home::new("open");
    let installed = home.install();
    let folder = home.0.join("targets");

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();

    assert!(matches!(home.targets().list(), Err(TargetsError::Open(_))));
    assert!(matches!(home.targets().plugin(&installed), Err(TargetsError::Open(_))));
    assert!(matches!(home.targets().install(&paper(), never), Err(TargetsError::Open(_))));
}

/// Plugins that are scripts, for what needs more than one.
#[cfg(unix)]
mod scripts {
    use super::*;

    fn script(home: &Home, name: &str, version: &str, first: &str) -> Candidate {
        let file = home.0.join(format!("{name}-{version}"));

        let text = format!(
            r#"#!/bin/sh
cat > /dev/null
{first}
echo '{{"protocol":2,"answer":{{"description":{{"name":"{name}","title":"{name}","version":"{version}",
"features":[],"options":[],"places":[{{"scope":"home","path":".{name}/"}}]}}}}}}'
"#
        );

        fs::write(&file, text).unwrap();

        Candidate::read(&file).unwrap()
    }

    #[test]
    fn another_plugin_for_the_same_target_needs_a_yes() {
        let home = Home::new("replaced");
        let targets = home.targets();
        let (old, new) = (script(&home, "desk", "1", ""), script(&home, "desk", "2", ""));

        targets.install(&old, never).unwrap();

        let kept = targets.install(&new, |_, _| false);

        assert!(matches!(kept, Err(TargetsError::Kept(name)) if name == "desk"));
        assert_eq!(targets.list().unwrap()[0].description.version, "1");
        assert_eq!(home.files().len(), 2);

        let (_, before) =
            targets.install(&new, |new, old| new.version == "2" && old.version == "1").unwrap();

        assert_eq!(before.unwrap().description.version, "1");
        assert_eq!(targets.list().unwrap()[0].description.version, "2");
        assert_eq!(home.files().len(), 2);
    }

    #[test]
    fn two_installations_at_once_keep_both() {
        let home = Home::new("both");
        let slow = script(&home, "slow", "1", "sleep 1");
        let fast = script(&home, "fast", "1", "");

        std::thread::scope(|scope| {
            scope.spawn(|| home.targets().install(&slow, never).unwrap());
            std::thread::sleep(std::time::Duration::from_millis(300));
            scope.spawn(|| home.targets().install(&fast, never).unwrap());
        });

        let targets = home.targets();
        let installed = targets.list().unwrap();

        assert_eq!(installed.len(), 2);
        assert!(installed.iter().all(|one| targets.plugin(one).is_ok()));
    }

    #[test]
    fn a_pipe_is_no_program() {
        let home = Home::new("pipe");
        let pipe = home.0.join("pipe");

        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        assert!(matches!(Candidate::read(&pipe), Err(TargetsError::File { .. })));
    }
}
