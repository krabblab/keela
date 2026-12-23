//! The command line's contract: what goes to each stream, and the exit code.

use std::process::{Command, Output, Stdio};

fn keela(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_keela")).args(arguments).output().unwrap()
}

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
    assert!(String::from_utf8(output.stderr).unwrap().contains("Usage: keela <COMMAND>"));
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
