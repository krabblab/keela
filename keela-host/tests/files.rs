//! What programs do with files.

mod support;

use std::fs;
use std::path::PathBuf;

use support::run_main;

/// A folder of its own for one test, which goes away with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("keela-host-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);

        for folder in ["notes/deep", "reports/full", "secret"] {
            fs::create_dir_all(path.join(folder)).unwrap();
        }

        for (file, content) in
            [("notes/a.md", "one"), ("reports/full/b.md", "two"), ("secret/key", "three")]
        {
            fs::write(path.join(file), content).unwrap();
        }

        Self(path)
    }

    /// Runs `code` in a program that may read `notes` and change `reports`, and gives what it
    /// printed. `here` is this folder.
    fn uses_files(&self, code: &str) -> String {
        // Windows takes both slashes, and a string in Keela only this one.
        let here = self.0.to_str().unwrap().replace('\\', "/");

        run_main(&format!(
            "allow {{ read = [\"{here}/notes\", \"{here}/reports\"], write = [\"{here}/reports\"] }}\n\nconst here = \"{here}\"\n\nfn main() -> Result {{\n{code}\n}}\n"
        ))
        .text
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_program_uses_the_files_it_may() {
    let folder = Folder::new("may");

    let text = folder.uses_files(
        r#"
  print("{files.read("{here}/notes/a.md")?} {files.list("{here}/notes")?.join(" ")}")
  files.write("{here}/reports/new/x.md", "a longer text")?
  files.write("{here}/reports/new/x.md", "short")?
  print(files.read("{here}/reports/new/x.md")?)
  files.remove("{here}/reports/new/x.md")?
  files.remove("{here}/reports/new")?
  print(files.list("{here}/reports")?.join(" "))"#,
    );

    assert_eq!(text, "one a.md deep/\nshort\nfull/\n");
}

#[test]
fn a_refused_attempt_says_why_and_changes_nothing() {
    let folder = Folder::new("refused");

    fs::write(folder.0.join("notes/bytes"), [0xff, 0xfe]).unwrap();

    let tries = [
        ("read(\"{here}/secret/key\")", "may not read"),
        ("read(\"{here}/notes/../secret/key\")", "may not read"),
        ("list(\"{here}\")", "may not read"),
        ("write(\"{here}/notes/a.md\", \"x\")", "may not change"),
        ("remove(\"{here}/secret/key\")", "may not change"),
        ("read(\"{here}/notes/none.md\")", "it is not there"),
        ("read(\"{here}/notes\")", "`files.list` gives its names"),
        ("list(\"{here}/notes/a.md\")", "it is a file"),
        ("read(\"{here}/notes/bytes\")", "it is not text"),
        ("write(\"{here}/reports/full\", \"x\")", "it is a folder"),
        ("write(\"{here}/reports/new.md/\", \"x\")", "it is a folder"),
        ("remove(\"{here}/reports/full\")", "the folder is not empty"),
        ("remove(\"{here}/reports\")", "and not for the folder itself"),
    ];

    for (call, wanted) in tries {
        let code = format!("  files.{call} else error {{ print(error.message) }}");
        let text = folder.uses_files(&code);

        assert!(text.contains(wanted), "{call}: {text}");
    }

    for (file, content) in
        [("notes/a.md", "one"), ("reports/full/b.md", "two"), ("secret/key", "three")]
    {
        assert_eq!(fs::read_to_string(folder.0.join(file)).unwrap(), content);
    }
}

#[cfg(unix)]
#[test]
fn a_link_counts_as_the_place_it_leads_to() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("links");

    symlink(folder.0.join("secret"), folder.0.join("reports/out")).unwrap();
    symlink(folder.0.join("notes/a.md"), folder.0.join("reports/in")).unwrap();

    let text = folder.uses_files(
        r#"
  print(files.read("{here}/reports/in")?)
  files.read("{here}/reports/out/key") else error { print(error.message) }
  files.write("{here}/reports/out/new", "x") else error { print(error.message) }
  files.remove("{here}/reports/out")?"#,
    );

    let lines: Vec<_> = text.lines().collect();

    assert_eq!(lines.len(), 3, "{text}");
    assert_eq!(lines[0], "one");
    assert!(lines[1].contains("may not read") && lines[1].contains("leads"), "{text}");
    assert!(lines[2].contains("may not change") && lines[2].contains("leads"), "{text}");

    // Only the link is gone.

    assert!(!folder.0.join("reports/out").exists());
    assert_eq!(fs::read_dir(folder.0.join("secret")).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_changed_file_keeps_who_may_use_it() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("mode");
    let file = folder.0.join("reports/full/b.md");

    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();

    assert_eq!(folder.uses_files("  files.write(\"{here}/reports/full/b.md\", \"new\")?"), "");
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::read_dir(folder.0.join("reports/full")).unwrap().count(), 1);
}
