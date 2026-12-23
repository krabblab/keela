//! Whatever a file holds, checking it ends soon and never in a panic.

#[path = "../../keela-syntax/tests/examples/mod.rs"]
#[allow(dead_code, reason = "other tests show where an example stands")]
mod examples;

use std::collections::HashMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

use examples::{fences, handbook};
use keela_types::{Project, check};

fn errors(text: &str) -> Vec<String> {
    let files = HashMap::from([("main".to_owned(), text.to_owned())]);
    let project = Project::load(&files, "main").unwrap();

    check(&project).iter().map(|problem| project.describe(problem)).collect()
}

#[test]
fn an_example_without_one_of_its_characters_never_ends_in_a_panic() {
    for chapter in ["types.md", "statements.md", "expressions.md", "declarations.md"] {
        for fence in fences(&handbook().join(chapter)) {
            if !fence.info.starts_with("keela") {
                continue;
            }

            let text = if fence.info.contains("statements") {
                format!("fn main() {{\n{}}}\n", fence.text)
            } else {
                fence.text
            };

            for (index, c) in text.char_indices() {
                errors(&format!("{}{}", &text[..index], &text[index + c.len_utf8()..]));
            }
        }
    }
}

/// A debug build needs a few seconds at most for files that would take hours if any step looked at
/// everything again for each line.
fn ends_soon(name: &str, text: &str) -> Vec<String> {
    let start = Instant::now();
    let found = errors(text);

    assert!(start.elapsed() < Duration::from_secs(20), "{name} took {:?}", start.elapsed());
    assert!(found.len() <= 100, "{name} gave {} errors", found.len());

    found
}

#[test]
fn a_file_built_to_be_slow_is_checked_in_time() {
    let lines = 20_000;

    let many = |line: &dyn Fn(usize) -> String| -> String { (0..lines).map(line).collect() };

    let chain = many(&|n| format!("const a{n} = a{}\n", n + 1)) + &format!("const a{lines} = 1\n");

    assert_eq!(ends_soon("a chain of constants", &chain), [""; 0]);

    let circle = many(&|n| format!("const a{n} = a{}\n", (n + 1) % lines));

    assert_eq!(ends_soon("a circle of constants", &circle).len(), 1);

    let nested = many(&|n| format!("const a{} = [a{n}]\n", n + 1)) + "const a0 = 1\n";
    let found = ends_soon("a list in a list in a list", &nested);

    assert!(found[0].contains("is nested too deeply"), "{found:?}");

    let records = many(&|n| format!("record R{n} {{ next: R{} }}\n", (n + 1) % lines));

    assert_eq!(ends_soon("a circle of records", &records).len(), 1);

    let held = many(&|n| format!("record R{n} {{ next: Option<R{}> }}\n", (n + 1) % lines))
        + "fn same(a: R0, b: R0) -> Bool { return a == b }\n";

    assert_eq!(ends_soon("records that hold each other", &held), [""; 0]);

    let values = many(&|n| format!("  v{n}\n"));

    let arms = many(&|n| format!("    E.v{n} => {n}\n"));

    let text = format!(
        "enum E {{\n{values}}}\nfn number(e: E) -> Int {{\n  return match e {{\n{arms}  }}\n}}\n"
    );

    assert_eq!(ends_soon("a match with many arms", &text), [""; 0]);

    let unknown = format!("fn main() {{\n{}}}\n", many(&|n| format!("  print(b{n})\n"))) + &chain;

    assert_eq!(ends_soon("many unknown names", &unknown).len(), 100);

    let locals = format!("fn main() {{\n{}}}\n", many(&|n| format!("  const b{n} = {n}\n")));

    assert_eq!(ends_soon("many local names", &locals), [""; 0]);

    let fields = many(&|n| format!("  f{n}: Int = 1\n"));
    let made = many(&|_| "R {}, ".to_owned());
    let text = format!("record R {{\n{fields}}}\nconst all = [{made}]\n");

    assert_eq!(ends_soon("many records with many fields", &text), [""; 0]);

    let taken = many(&|_| "  _ = [1].map(x => 1)\n".to_owned());
    let text = format!("fn f({}x: Int) {{\n{taken}}}\n", " ".repeat(1_000_000));

    assert_eq!(ends_soon("a taken name on a long line", &text).len(), 100);

    let changed = many(&|_| "    last = save()\n".to_owned());
    let loops = "  while true {\n".repeat(30);

    let text = format!(
        "fn save() -> Result {{ return }}\nfn f() {{\n  var last = save()\n{loops}{changed}    \
         _ = last\n{}}}\n",
        "}\n".repeat(30)
    );

    assert_eq!(ends_soon("a result that changes in many loops", &text), [""; 0]);

    let unknown = many(&|n| format!("use a{n}\n"));

    assert_eq!(ends_soon("many files that are not there", &unknown).len(), 100);
}

#[test]
fn checking_needs_no_more_stack_than_reading() {
    let mut texts = Vec::new();

    for (open, close) in [
        ("(", ")"),
        ("[", "]"),
        ("if true { ", " } else { 1 }"),
        ("[1].map(item => ", ")"),
        ("some(", ")"),
        ("\"{", "}\""),
        ("some(1) else ", ""),
        ("-(", ")"),
    ] {
        // As deep as the parser lets it be.
        let deepest = (1..200)
            .map(|depth| format!("const a = {}1{}\n", open.repeat(depth), close.repeat(depth)))
            .take_while(|text| !errors(text).iter().any(|error| is_about_depth(error)))
            .last();

        texts.extend(deepest);
    }

    let mut sum = "const a = 1".to_owned();

    for _ in 0..198 {
        write!(sum, " + 1").unwrap();
    }

    texts.push(sum);

    // Reading these takes three quarters of it in a debug build, and an optimized one needs a sixth.
    let small = std::thread::Builder::new().stack_size(2 * 1024 * 1024);

    let checked = small.spawn(move || texts.iter().map(|text| errors(text).len()).max());

    assert!(checked.unwrap().join().is_ok());
}

fn is_about_depth(error: &str) -> bool {
    error.contains("nested too deeply") || error.contains("too long")
}
