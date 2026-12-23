//! What programs do with commands.

mod support;

use support::run_main;

/// Runs `code` in a program that may use a few commands, and gives what it printed.
#[cfg(unix)]
fn uses_commands(code: &str) -> String {
    run_main(&format!(
        "allow {{ run = [\"sh\", \"tests/programs/count.sh\", \"none-of-this\", \"./none\"] }}\n\nfn main() -> Result {{\n{code}\n}}\n"
    ))
    .text
}

#[cfg(unix)]
#[test]
fn a_program_runs_the_commands_it_may() {
    let text = uses_commands(
        r#"
  print(commands.run("tests/programs/count.sh", ["$HOME; echo *", "b"])?.trim())
  print(commands.run("sh", ["-c", "pwd; cat"])?.trim())

  const ended = commands.attempt("sh", ["-c", "echo out; echo wrong >&2; exit 3"])?

  print("{ended.status} {ended.output.trim()} {ended.errors.trim()}")
  print(commands.run("sh", ["-c", "sleep 60 & echo gone"], 20.seconds)?.trim())"#,
    );

    // Nothing reads the arguments but the command, and there is no input to wait for.
    let lines: Vec<_> = text.lines().collect();

    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], "2 $HOME; echo *");
    assert!(lines[1].ends_with("/keela-host"), "{text}");
    assert_eq!(lines[2], "3 out wrong");
    assert_eq!(lines[3], "gone");
}

#[cfg(unix)]
#[test]
fn a_command_that_goes_wrong_is_a_failure() {
    let tries = [
        ("\"ls\"", "may not run `ls`. Add it to `run = [...]`"),
        ("\"/bin/sh\"", "may not run `/bin/sh`"),
        ("\" curl -H secret https://x.example\"", "may not run `curl` with something behind it"),
        ("\"sh -c ls\"", "A command stands alone, and what it gets comes after it, as in `(\"sh\""),
        ("\"none-of-this\"", "cannot run `none-of-this`: there is no such command here"),
        ("\"./none\"", "cannot run `./none`: there is no such command here"),
        ("\"sh\", [\"-c\", \"echo a; echo last >&2; exit 4\"]", "`sh` ended with status 4: last"),
        ("\"sh\", [\"-c\", \"kill -9 $$\"]", "`sh` was ended by signal 9"),
        ("\"sh\", [\"-c\", \"printf '\\\\377'\"]", "cannot read what `sh` printed: it is not text"),
        ("\"sh\", [\"-c\", \"yes\"]", "`sh` printed more than 10 MB, and was stopped"),
        ("\"sh\", [\"-c\", \"sleep 60\"], 1.seconds", "`sh` took longer than 1 second"),
        ("\"sh\", [], 0.seconds", "It needs some time"),
    ];

    for (values, wanted) in tries {
        let code = format!("  commands.run({values}) else error {{ print(error.message) }}");
        let text = uses_commands(&code);

        assert!(text.contains(wanted), "{values}: {text}");
    }
}

#[cfg(unix)]
#[test]
fn a_program_that_stops_does_not_wait_for_its_commands() {
    let start = std::time::Instant::now();

    let text = uses_commands(
        r#"
  parallel for seconds in [60, 0] {
    if seconds == 0 {
      commands.run("sh", ["-c", "sleep 0.3"]) else ""
      print("{1 / seconds}")
    }

    commands.run("sh", ["-c", "sleep {seconds}"]) else ""
  }"#,
    );

    assert!(text.contains("this divides by zero"), "{text}");
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[cfg(unix)]
#[test]
fn arguments_count_as_memory() {
    let text = uses_commands(
        r#"
  var long = "aaaaaaaaaaaaaaaa"
  for i in 1 to 21 { long = "{long}{long}" }

  const many = for i in 1 to 40 { long }

  commands.run("sh", many)?"#,
    );

    assert!(text.contains("this needs more than 1000 MB of memory"), "{text}");
}

#[cfg(windows)]
#[test]
fn a_program_runs_commands_on_windows() {
    let source = r#"allow { run = ["cmd", "ping"] }

fn main() -> Result {
  const ended = commands.attempt("cmd", ["/c", "echo out& exit 3"])?

  print("{ended.status} {ended.output.trim()}")
  commands.run("cmd", ["/c", "exit 4"]) else error { print(error.message) }

  commands.run("cmd", ["/c", "ping -n 60 127.0.0.1"], 2.seconds) else error {
    print(error.message)
  }

  commands.run("none") else error { print(error.message) }
}
"#;

    let start = std::time::Instant::now();
    let text = run_main(source).text;
    let lines: Vec<_> = text.lines().collect();

    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], "3 out");
    assert_eq!(lines[1], "`cmd` ended with status 4");
    assert!(lines[2].starts_with("`cmd` took longer than 2 seconds"), "{text}");
    assert!(lines[3].contains("may not run `none`"), "{text}");
    assert!(start.elapsed().as_secs() < 30, "what the command started goes on");
}
