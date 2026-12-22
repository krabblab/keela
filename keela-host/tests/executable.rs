//! A packed executable runs on its own, on whatever system runs this test.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::{Mutex, PoisonError},
};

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
    keela_compiler::native(&wat::parse_str(source).unwrap()).unwrap()
}

fn error(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn a_program_prints_and_sets_the_exit_code() {
    let output = run(
        "prints",
        &compiled(
            r#"(module
                (import "keela" "print" (func $print (param i32 i32)))
                (memory (export "memory") 1)
                (data (i32.const 8) "hello\n")
                (func (export "main") (result i32)
                    (call $print (i32.const 8) (i32.const 6))
                    (i32.const 7)))"#,
        ),
    );

    assert_eq!(output.status.code(), Some(7), "{}", error(&output));
    assert_eq!(output.stdout, b"hello\n");
}

#[test]
fn a_program_that_crashes_or_reaches_outside_its_memory_fails_cleanly() {
    let crash =
        run("crash", &compiled(r#"(module (func (export "main") (result i32) unreachable))"#));

    let outside = run(
        "outside",
        &compiled(
            r#"(module
                (import "keela" "print" (func $print (param i32 i32)))
                (memory (export "memory") 1)
                (func (export "main") (result i32)
                    (call $print (i32.const 65530) (i32.const 100))
                    (i32.const 0)))"#,
        ),
    );

    assert_eq!(crash.status.code(), Some(1));
    assert!(error(&crash).starts_with("The program stopped: "), "{}", error(&crash));
    assert_eq!(outside.status.code(), Some(1));
    assert!(error(&outside).contains("the text is outside the memory"), "{}", error(&outside));
}

#[test]
fn a_program_that_never_returns_from_recursion_fails_cleanly() {
    let output = run(
        "recursion",
        &compiled(
            r#"(module (func $again (export "main") (result i32) (i32.add (call $again) (i32.const 1))))"#,
        ),
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(error(&output).contains("call stack exhausted"), "{}", error(&output));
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
