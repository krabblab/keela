//! The command line's contract: what goes to each stream, and the exit code.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn keela(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_keela")).args(arguments).output().unwrap()
}

/// A folder of its own for one test, which goes away with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));

        let _ = fs::remove_dir_all(&folder.0);

        fs::create_dir_all(&folder.0).unwrap();

        for (file, text) in files {
            let path = folder.0.join(file);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        folder
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_keela"));

        command
            .args(arguments)
            .current_dir(&self.0)
            .env_remove("CLICOLOR_FORCE")
            .env_remove("NO_COLOR");

        // The cache of whoever runs the tests stays as it is.
        for name in ["XDG_CACHE_HOME", "HOME", "LOCALAPPDATA"] {
            command.env(name, self.0.join(".cache"));
        }

        command
    }

    /// Runs a command here, and returns its exit code, its result, and what it says beside it.
    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        let output = self.command(arguments).output().unwrap();

        // Windows writes its own separator between folders.
        let text = |bytes| String::from_utf8(bytes).unwrap().replace('\\', "/");

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PAGE: &str = "https://github.com/krabblab/keela/blob/main/keela-handbook/errors.md";

#[test]
fn version_prints_the_name_and_number() {
    let expected = format!("keela {}\n", env!("CARGO_PKG_VERSION"));

    for arguments in [["version"], ["--version"]] {
        let output = keela(&arguments);

        assert!(output.status.success());
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn an_unknown_command_is_a_usage_error_on_standard_error() {
    let output = keela(&["pinch"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).unwrap().contains("'pinch'"));
}

#[test]
fn no_command_shows_the_help() {
    let output = keela(&[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr).unwrap().contains("Usage: keela [OPTIONS] <COMMAND>"));
}

#[test]
fn check_shows_each_mistake_in_its_line() {
    let folder = Folder::new(
        "check",
        &[
            ("team/main.keela", "use names.first\n\nfn main() {\n\tprint(nmae)\n}\n"),
            ("team/names.keela", "pub const first = \"\u{6f22}\u{202e}\" + 2\n"),
        ],
    );

    let expected = format!(
        "team/main.keela:4:8: there is no `nmae` here [K201]
  4 |  print(nmae)
    |        ^^^^
Give it a value with `const nmae = ...`, or bring it with `use`.

team/names.keela:1:19: this adds numbers, and here is a String [K309]
  1 | pub const first = \"\u{6f22}\u{fffd}\" + 2
    |                   ^^^^^
Put strings together in one, as in `\"{{first}}{{second}}\"`.

2 mistakes. Read about K201 on {PAGE}#k201
"
    );

    assert_eq!(folder.run(&["check", "team/main.keela"]), (1, expected, String::new()));
}

#[test]
fn check_says_when_all_is_well() {
    let folder = Folder::new("well", &[("main.keela", "fn main() {}\n")]);

    assert_eq!(folder.run(&["check"]), (0, "No mistakes in 1 file.\n".into(), String::new()));
}

#[test]
fn check_works_out_what_stands_at_the_top() {
    let folder = Folder::new("constants", &[("main.keela", "const none_left = 1 / 0\n")]);
    let (code, text, _) = folder.run(&["check"]);

    assert_eq!(code, 1);
    assert!(text.starts_with("main.keela:1:19: this divides by zero [K702]\n"), "{text}");
}

#[test]
fn run_prints_what_the_program_prints_and_nothing_else() {
    let source = "use names.first\n\nfn main() { print(first) }\n";

    let folder = Folder::new(
        "run",
        &[("team/main.keela", source), ("team/names.keela", "pub const first = \"ada\"\n")],
    );

    // The second time it comes from the cache.
    for _ in 0..2 {
        let expected = (0, "ada\n".to_owned(), String::new());

        assert_eq!(folder.run(&["run", "team/main.keela"]), expected);
    }

    let (code, text, _) = folder.run(&["run", "team/main.keela", "--json"]);
    let (printed, result) = text.split_once('\n').unwrap();
    let result: serde_json::Value = serde_json::from_str(result).unwrap();

    assert_eq!((code, printed), (0, "ada"));
    assert_eq!(result["command"], "run");
    assert_eq!(result["ok"], true);
}

/// The files in a folder and those in it.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());

    paths.flat_map(|path| if path.is_dir() { files_in(&path) } else { vec![path] }).collect()
}

#[test]
fn run_uses_the_program_that_it_kept() {
    let folder = Folder::new(
        "kept",
        &[
            ("one.keela", "fn main() { print(\"one\") }\n"),
            ("two.keela", "fn main() { print(\"two\") }\n"),
        ],
    );

    assert_eq!(folder.run(&["run", "one.keela"]).1, "one\n");

    let one = files_in(&folder.0.join(".cache")).pop().unwrap();

    assert_eq!(folder.run(&["run", "two.keela"]).1, "two\n");

    let two = files_in(&folder.0.join(".cache")).into_iter().find(|path| *path != one).unwrap();

    // Only somebody who looks there can print the wrong word now.
    fs::copy(two, one).unwrap();

    assert_eq!(folder.run(&["run", "one.keela"]).1, "two\n");
}

#[test]
fn run_keeps_the_end_of_a_program_apart_from_its_output() {
    let source = "fn main() -> Result {\n  print(\"before\")\n  return failed(\"No luck\")\n}\n";
    let folder = Folder::new("ended", &[("main.keela", source)]);

    let expected = format!(
        "main.keela:3:10: No luck [K705]
  3 |   return failed(\"No luck\")
    |          ^^^^^^^^^^^^^^^^^

1 mistake. Read about K705 on {PAGE}#k705
"
    );

    assert_eq!(folder.run(&["run"]), (1, "before\n".to_owned(), expected));
}

#[test]
fn run_does_not_begin_with_a_mistake_or_without_a_beginning() {
    let cases = [
        ("fn main() {\n  print(\"before\")\n  print(nmae)\n}\n", "main.keela:3:9: ", "[K201]"),
        ("fn other() {}\n", "main.keela:1:1: nothing here says where", "[K706]"),
        ("fn main(name: String) { print(name) }\n", "main.keela:1:9: nobody gives", "[K706]"),
    ];

    for (source, start, code) in cases {
        let folder = Folder::new("beginning", &[("main.keela", source)]);
        let (exit, text, errors) = folder.run(&["run"]);

        assert_eq!((exit, errors.as_str()), (1, ""), "{source}");
        assert!(text.starts_with(start) && text.contains(code), "{text}");
    }
}

#[test]
fn run_takes_no_more_memory_than_it_may() {
    let source = "fn main() {
  var all = [\"\"]
  while true { all = all.add(\"{all.length()}\") }
}
";

    let folder = Folder::new("memory", &[("main.keela", source)]);
    let (code, _, errors) = folder.run(&["run", "--memory", "5"]);

    assert_eq!(code, 1);
    assert!(errors.contains("this needs more than 5 MB of memory [K704]"), "{errors}");
    assert_eq!(folder.run(&["run", "--memory", "0"]).0, 2);
}

#[test]
fn a_program_ends_quietly_when_nobody_reads_any_more() {
    let source = "fn main() { while true { print(\"again\") } }\n";
    let folder = Folder::new("unread", &[("main.keela", source)]);
    let mut command = folder.command(&["run"]);

    let mut running = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();

    let mut start = [0; 6];

    running.stdout.take().unwrap().read_exact(&mut start).unwrap();

    let ended = running.wait_with_output().unwrap();

    assert_eq!(&start, b"again\n");
    assert_eq!((ended.status.code(), ended.stderr), (Some(0), Vec::new()));
}

#[test]
fn a_long_line_is_cut_around_its_mistake() {
    let line = format!("const a = [\"{}\", nmae, \"{}\"]\n", "x".repeat(200), "y".repeat(200));
    let folder = Folder::new("long", &[("main.keela", line.as_str())]);
    let (_, text, _) = folder.run(&["check"]);
    let lines: Vec<_> = text.lines().collect();

    assert!(lines[1].starts_with("  1 | ...xxx") && lines[1].ends_with("yyy..."), "{text}");
    assert_eq!(lines[1].find("nmae"), lines[2].find('^'), "{text}");
}

#[test]
fn a_file_that_is_not_there_has_its_own_exit_code() {
    let folder = Folder::new("missing", &[]);

    let expected = (3, String::new(), "there is no file main.keela. [K001]\n".to_owned());

    assert_eq!(folder.run(&["check"]), expected);
    assert_eq!(folder.run(&["fmt", "main.keela"]).0, 3);
}

#[test]
fn json_keeps_its_shape() {
    let folder = Folder::new("json", &[("main.keela", "const a: String = 1\n")]);

    let expected = format!(
        r#"{{"version":1,"command":"check","ok":false,"complete":true,"errors":[{{"code":"K301","message":"expected a String, found an Int","help":"Put it into a string, as in `\"{{...}}\"`","file":"main.keela","start":{{"line":1,"column":19}},"end":{{"line":1,"column":20}},"explanation":"{PAGE}#k301"}}]}}"#
    );

    let raw = folder.command(&["check", "--json"]).output().unwrap();

    assert_eq!(String::from_utf8(raw.stdout).unwrap(), expected + "\n");

    let expected = format!(
        r#"{{"version":1,"command":"check","ok":false,"complete":false,"errors":[{{"code":"K001","message":"there is no file no.keela","help":null,"file":"no.keela","start":null,"end":null,"explanation":"{PAGE}#k001"}}]}}"#
    );

    assert_eq!(folder.run(&["--json", "check", "no.keela"]), (3, expected + "\n", String::new()));

    let expected =
        r#"{"version":1,"command":"fmt","ok":true,"complete":true,"errors":[],"changed":[]}"#;

    assert_eq!(folder.run(&["fmt", "--json"]), (0, format!("{expected}\n"), String::new()));

    let version = env!("CARGO_PKG_VERSION");

    let expected = format!(
        r#"{{"version":1,"command":"version","ok":true,"complete":true,"errors":[],"keela":"{version}"}}"#
    );

    assert_eq!(folder.run(&["version", "--json"]), (0, expected + "\n", String::new()));
}

#[test]
fn fmt_changes_only_what_it_should() {
    let folder = Folder::new(
        "fmt",
        &[
            ("main.keela", "const  a=1"),
            ("good.keela", "const a = 1\n"),
            ("team/other.keela", "const b   = 2\n"),
            (".hidden/tool.keela", "const  c=1"),
            ("notes.txt", "const  d=1"),
        ],
    );

    let listed = "main.keela\nteam/other.keela\n2 files are not formatted. Run the same command without `--check`.\n";

    assert_eq!(folder.run(&["fmt", "--check"]), (1, listed.into(), String::new()));
    assert_eq!(folder.read("main.keela"), "const  a=1");

    assert_eq!(
        folder.run(&["fmt"]),
        (0, "main.keela\nteam/other.keela\nFormatted 2 files.\n".into(), String::new())
    );

    assert_eq!(folder.read("main.keela"), "const a = 1\n");
    assert_eq!(folder.read("team/other.keela"), "const b = 2\n");
    assert_eq!(folder.read(".hidden/tool.keela"), "const  c=1");
    assert_eq!(folder.read("notes.txt"), "const  d=1");

    let again = (0, "3 files are formatted already.\n".to_owned(), String::new());

    assert_eq!(folder.run(&["fmt"]), again);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 5, "a file was left behind");
}

#[test]
fn check_says_what_it_did_not_look_at() {
    let folder = Folder::new(
        "early",
        &[
            ("main.keela", "const b: Int = \"x\"\nlet c = 1\n"),
            ("many.keela", &"const a: Int = b\n".repeat(150)),
        ],
    );

    let (code, text, _) = folder.run(&["check"]);

    assert!(code == 1 && text.starts_with("main.keela:2:1:"), "{text}");
    assert!(text.ends_with("\nTypes are checked once it is fixed.\n"), "{text}");

    let (_, text, _) = folder.run(&["check", "many.keela"]);

    assert!(text.contains("\n100 mistakes."), "{text}");
    assert!(text.ends_with("No more than 100 are shown for a program or file.\n"), "{text}");
}

#[test]
fn a_file_is_formatted_once_whatever_it_is_called() {
    let folder = Folder::new("twice", &[("main.keela", "const  a = 1\n")]);
    let (code, text, _) = folder.run(&["fmt", "--check", ".", "./main.keela", "main.keela"]);

    assert_eq!(code, 1);
    assert!(text.starts_with("main.keela\n1 file is not formatted."), "{text}");
}

#[test]
fn fmt_says_nothing_about_files_it_could_not_look_for() {
    let folder = Folder::new("nothing", &[("a.txt", "")]);
    let (code, text, errors) = folder.run(&["fmt", "nofile.keela"]);

    assert!(code == 3 && text.is_empty() && errors.contains("nofile.keela"), "{text}{errors}");
    assert_eq!(folder.run(&["fmt"]), (0, "No Keela files found.\n".into(), String::new()));
}

#[cfg(unix)]
#[test]
fn a_file_is_written_where_no_other_can_be_made() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("closed", &[("in/main.keela", "const  a = 1\n")]);
    let inside = folder.0.join("in");
    let long = format!("{}.keela", "a".repeat(245));

    fs::write(folder.0.join(&long), "const  a = 1\n").unwrap();
    fs::set_permissions(&inside, fs::Permissions::from_mode(0o555)).unwrap();

    let (code, _, errors) = folder.run(&["fmt"]);

    fs::set_permissions(&inside, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(code == 0 && errors.is_empty(), "{errors}");
    assert_eq!(folder.read("in/main.keela"), "const a = 1\n");
    assert_eq!(folder.read(&long), "const a = 1\n");
}

#[cfg(unix)]
#[test]
fn every_name_of_a_file_shows_the_new_text() {
    let folder = Folder::new("names", &[("main.keela", "const  a = 1\n")]);

    fs::hard_link(folder.0.join("main.keela"), folder.0.join("other")).unwrap();

    assert_eq!(folder.run(&["fmt"]).0, 0);
    assert_eq!(folder.read("other"), "const a = 1\n");
}

#[test]
fn a_file_with_a_mistake_does_not_stop_the_others() {
    let folder = Folder::new("mixed", &[("a.keela", "const a = \n"), ("b.keela", "const  b=1\n")]);

    let (code, text, _) = folder.run(&["fmt"]);

    assert_eq!(code, 1);
    assert!(text.contains("a.keela:1:10:") && text.ends_with("Formatted 1 file.\n"), "{text}");
    assert_eq!(folder.read("a.keela"), "const a = \n");
    assert_eq!(folder.read("b.keela"), "const b = 1\n");
}

#[test]
fn a_protected_file_is_left_alone() {
    let folder = Folder::new("protected", &[("main.keela", "const  a=1")]);
    let path = folder.0.join("main.keela");
    let mut permissions = path.metadata().unwrap().permissions();

    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone()).unwrap();

    let (code, _, said) = folder.run(&["fmt"]);

    assert_eq!(code, 3);
    assert!(said.contains("main.keela cannot be written") && said.contains("[K005]"), "{said}");
    assert_eq!(folder.read("main.keela"), "const  a=1");

    // Windows does not remove a protected file.
    #[allow(clippy::permissions_set_readonly_false, reason = "the file goes away right after")]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).unwrap();
}

#[cfg(unix)]
#[test]
fn a_link_and_the_permissions_of_its_file_stay() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let folder = Folder::new("link", &[("real.keela", "const  a=1")]);
    let real = folder.0.join("real.keela");

    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("real.keela", folder.0.join("link.keela")).unwrap();

    assert_eq!(folder.run(&["fmt", "link.keela"]).0, 0);
    assert!(folder.0.join("link.keela").is_symlink());
    assert_eq!(folder.read("real.keela"), "const a = 1\n");
    assert_eq!(real.metadata().unwrap().permissions().mode() & 0o777, 0o640);
}

#[test]
fn color_follows_the_terminal() {
    let folder = Folder::new("color", &[("main.keela", "const a: String = 1\n")]);

    let colored = |name: &str| {
        let output = folder.command(&["check"]).env(name, "1").output().unwrap();

        output.stdout.contains(&0x1b)
    };

    assert!(colored("CLICOLOR_FORCE"));
    assert!(!colored("NO_COLOR"));
    assert!(!colored("UNRELATED"));
}

/// Keela never calls home. Without any network, every command does the same.
#[cfg(target_os = "linux")]
#[test]
fn every_command_works_without_a_network() {
    let folder = Folder::new("offline", &[("main.keela", "fn main() {}\n")]);

    // An own user is enough on most machines, and others let an administrator do it.
    let ways: [&[&str]; 2] = [&["unshare", "-rn"], &["sudo", "-n", "unshare", "-n"]];

    let alone = |way: &[&str], command: &[&str]| {
        let output =
            Command::new(way[0]).args(&way[1..]).args(command).current_dir(&folder.0).output();

        output.is_ok_and(|output| output.status.success())
    };

    let Some(way) = ways.into_iter().find(|way| alone(way, &["true"])) else {
        assert!(std::env::var_os("CI").is_none(), "CI has to run this test");
        eprintln!("skipped: this machine does not allow a process without a network");

        return;
    };

    for command in [&["check"][..], &["fmt"], &["fmt", "--check"], &["run"], &["version"]] {
        let command = [&[env!("CARGO_BIN_EXE_keela")], command].concat();

        assert!(alone(way, &command), "{command:?} needs a network");
    }
}

#[test]
fn a_closed_output_ends_quietly() {
    let (reader, writer) = std::io::pipe().unwrap();

    drop(reader);

    let output = Command::new(env!("CARGO_BIN_EXE_keela"))
        .arg("version")
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
}

// Only Linux has a device that refuses every write.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_is_reported_on_standard_error() {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_keela"))
        .arg("version")
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr).unwrap().starts_with("keela: "));
}
