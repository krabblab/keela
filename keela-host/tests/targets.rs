//! Installing target plugins, and what happens when somebody changes one.

use std::fs;
use std::path::{Path, PathBuf};

use keela_host::{Candidate, Installed, Targets, TargetsError};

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

        names.sort();
        names
    }

    fn install(&self) -> Installed {
        self.targets().install(&paper()).unwrap().0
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

fn paper() -> Candidate {
    Candidate::read(Path::new(env!("CARGO_BIN_EXE_keela-paper"))).unwrap()
}

#[test]
fn a_plugin_is_kept_as_it_was_trusted() {
    let home = Home::new("kept");
    let targets = home.targets();

    assert_eq!(targets.list().unwrap(), []);
    assert_eq!(home.files(), [""; 0], "looking makes no folder");

    let (installed, before) = targets.install(&paper()).unwrap();

    assert_eq!(installed.description.name, "paper");
    assert_eq!(before, None);
    assert_eq!(targets.list().unwrap(), std::slice::from_ref(&installed));
    assert_eq!(targets.plugin(&installed).unwrap().describe().unwrap(), installed.description);

    // The same one again changes nothing, and is told as what was there before.

    assert_eq!(targets.install(&paper()).unwrap(), (installed.clone(), Some(installed.clone())));
    assert_eq!(home.files().len(), 2);

    assert_eq!(targets.remove("other").unwrap(), None);
    assert_eq!(targets.remove("paper").unwrap(), Some(installed));
    assert_eq!(home.files(), [""; 0]);
}

#[test]
fn a_program_that_is_no_plugin_leaves_nothing() {
    let home = Home::new("none");
    let file = home.0.join("text");

    fs::write(&file, "nothing that runs").unwrap();

    let candidate = Candidate::read(&file).unwrap();

    assert!(matches!(home.targets().install(&candidate), Err(TargetsError::Plugin(_))));
    assert_eq!(home.files(), [""; 0]);

    // One that is there already stays.
    home.install();

    assert!(home.targets().install(&candidate).is_err());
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

    fs::write(home.record(), "{\"version\": 2, \"later\": true}").unwrap();

    assert!(matches!(home.targets().list(), Err(TargetsError::Later(_))));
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
    assert!(matches!(home.targets().install(&paper()), Err(TargetsError::Open(_))));
}
