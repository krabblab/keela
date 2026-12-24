//! A packed executable runs on its own, on whatever system runs this test.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::{Mutex, PoisonError},
};

use keela_host::{System, runtime_of};
use keela_types::{Project, checked};

const RUNTIME: &str = env!("CARGO_BIN_EXE_keela-runtime");

/// Held while a test writes or starts an executable.
///
/// A process that starts in the middle of another test's write inherits the open file, and Linux
/// refuses to run a file that anyone still has open for writing.
static STARTING: Mutex<()> = Mutex::new(());

/// Packs a program onto the runtime and runs it.
fn run(name: &str, program: &[u8]) -> Output {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(file);
    let _guard = STARTING.lock().unwrap_or_else(PoisonError::into_inner);

    // macOS remembers a file's signature, and stops one that was changed in place.
    let _ = fs::remove_file(&path);

    // A copy keeps the runtime's permission to run.
    fs::copy(RUNTIME, &path).unwrap();
    fs::write(&path, keela_host::pack(&fs::read(RUNTIME).unwrap(), program).unwrap()).unwrap();

    Command::new(path).output().unwrap()
}

fn compiled(source: &str) -> Vec<u8> {
    let files = HashMap::from([("main".to_owned(), source.to_owned())]);
    let project = Project::load(&files, "main").unwrap();
    let checked = checked(&project).unwrap();

    keela_compiler::compile(&checked).unwrap().build(System::here().unwrap()).unwrap()
}

fn error(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn a_runtime_says_what_it_is_for() {
    let runtime = fs::read(RUNTIME).unwrap();
    let here = System::here().unwrap();

    assert_eq!(runtime_of(&runtime), Some((env!("CARGO_PKG_VERSION"), here.name)));
}

#[test]
fn a_program_prints_and_ends_well() {
    let output = run("prints", &compiled("fn main() { print(\"hello\") }"));

    assert_eq!(output.status.code(), Some(0), "{}", error(&output));
    assert_eq!(output.stdout, b"hello\n");
}

#[test]
fn a_program_that_was_built_keeps_to_its_permissions() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("permissions");

    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("open"), "open").unwrap();
    fs::write(folder.join("closed"), "closed").unwrap();

    let path = |name: &str| folder.join(name).display().to_string().replace('\\', "\\\\");
    let (open, closed) = (path("open"), path("closed"));

    let source = format!(
        "allow {{ read = [\"{open}\"] }}\nfn main() -> Result {{\n  print(files.read(\"{open}\")?)\n  print(files.read(\"{closed}\")?)\n}}"
    );

    let output = run("permissions-program", &compiled(&source));

    assert_eq!(output.stdout, b"open\n");
    assert!(error(&output).contains("this program may not read"), "{}", error(&output));
}

#[test]
fn a_failure_cannot_move_the_cursor() {
    let source = "fn main() -> Result { return failed(\"\\u{1b}[2Jgone\") }";
    let output = run("control", &compiled(source));

    assert_eq!(error(&output), "main.keela:1:30: \u{fffd}[2Jgone\n");
}

#[test]
fn a_failure_ends_the_program_with_its_message_and_place() {
    let source = "fn main() -> Result {\n  print(\"before\")\n  return failed(\"No luck\")\n}";
    let output = run("failure", &compiled(source));

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"before\n");
    assert_eq!(error(&output), "main.keela:3:10: No luck\n");
}

#[test]
fn a_program_that_never_returns_from_recursion_fails_cleanly() {
    let source =
        "fn again(n: Int) -> Int { return again(n) + 1 }\nfn main() { print(\"{again(1)}\") }";

    let output = run("recursion", &compiled(source));

    assert_eq!(output.status.code(), Some(1));
    assert!(error(&output).contains("too many functions wait"), "{}", error(&output));
}

#[test]
fn bytes_that_are_not_a_program_are_refused() {
    let output = run("foreign", b"not native code");

    assert_eq!(output.status.code(), Some(1));
    assert!(error(&output).contains("Build it again."), "{}", error(&output));
}

#[test]
fn a_runtime_without_a_program_says_how_to_build_one() {
    let _guard = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let output = Command::new(RUNTIME).output().unwrap();

    assert_eq!(output.status.code(), Some(1));

    assert_eq!(
        error(&output).trim_end(),
        "This executable holds no program. Build it with keela build, or download it again."
    );
}
