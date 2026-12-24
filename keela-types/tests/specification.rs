//! Runs the examples of the chapters on types and modules through the checker. One that must be
//! rejected shows the exact errors.

#[path = "../../keela-syntax/tests/examples/mod.rs"]
mod examples;

use std::collections::HashMap;

use examples::{Fence, fences, handbook};
use keela_types::{Project, check};

/// What the checker says about a project whose main file is `main.keela`.
fn errors(files: &HashMap<String, String>, inside: bool) -> String {
    let targets = [
        include_str!("../../keela-target/tests/targets/desk.json"),
        include_str!("../../keela-target/tests/targets/phone.json"),
    ];

    let targets = targets.map(|target| serde_json::from_str(target).unwrap()).to_vec();
    let project = Project::load(files, "main").unwrap().for_targets(targets);

    check(&project)
        .iter()
        .map(|problem| {
            let line =
                project.source(problem.file).unwrap().position(problem.diagnostic.span.start).line;

            // Statements stand inside a function, whose line does not count.
            let shown = if inside { line - 1 } else { line };

            let place = format!("main.keela:{line}:");

            project.describe(problem).replacen(&place, &format!("{shown}:"), 1) + "\n"
        })
        .collect()
}

fn main_file(fence: &Fence) -> (String, bool) {
    let inside = fence.info.contains("statements");

    if inside {
        (format!("fn main() {{\n{}}}\n", fence.text), true)
    } else {
        (fence.text.clone(), false)
    }
}

#[test]
fn every_example_does_what_it_says() {
    let mut wrong = Vec::new();
    let mut count = 0;

    for chapter in ["types.md", "modules.md", "evaluation.md", "permissions.md"] {
        let fences = fences(&handbook().join(chapter));
        let mut around = HashMap::new();
        let mut section = String::new();

        for (index, fence) in fences.iter().enumerate() {
            if fence.section != section {
                section.clone_from(&fence.section);
                around.clear();
            }

            let Some(info) = fence.info.strip_prefix("keela") else {
                continue;
            };

            // Other files of the project stand before the main one.
            if let Some(name) = info.trim().strip_suffix(".keela") {
                around.insert(name.replace('/', "."), fence.text.clone());
                continue;
            }

            count += 1;

            let (text, inside) = main_file(fence);
            let mut files = around.clone();

            files.insert("main".to_owned(), text);

            // The text is what it prints, or shows only once the constants are worked out. A test
            // of the runtime looks at both.
            if fence.section.starts_with("evaluation.md") && !fence.text.contains("greet(") {
                assert_eq!(errors(&files, inside), "", "{}", fence.place);

                continue;
            }

            // Only the compiler refuses an answer with a type, and a test of the runtime looks at that.
            let is_asked = fence.section == "permissions.md, Agents"
                && fence.text.contains("fn main")
                || fence.section == "types.md, Agents" && fence.text.contains("as Verdict");

            if is_asked {
                assert_eq!(errors(&files, inside), "", "{}", fence.place);

                continue;
            }

            let wanted = if info.ends_with("rejected") {
                let next = fences.get(index + 1).filter(|next| next.info == "text");
                next.map_or("the example needs a `text` block with its errors", |next| &next.text)
            } else {
                ""
            };

            let found = errors(&files, inside);

            if found != wanted {
                wrong.push(format!("{}\nsays:\n{found}and should say:\n{wanted}", fence.place));
            }
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(count > 30, "only {count} examples were found");
}
