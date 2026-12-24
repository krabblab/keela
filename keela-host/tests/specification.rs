//! Runs the examples of the specification as programs, through the same steps as `keela run`.

mod support;

#[path = "../../keela-syntax/tests/examples/mod.rs"]
mod examples;

use std::collections::HashMap;

use examples::{fences, handbook};
use keela_compiler::setup;
use keela_syntax::Code;
use keela_types::{Project, checked};
use support::{compiles, run, targets};

/// The mistakes in a project, also those that show only when its constants are worked out.
fn problems(files: &HashMap<String, String>) -> Vec<(Code, String)> {
    let project = Project::load(files, "main").unwrap().for_targets(targets());

    let found = match checked(&project) {
        Ok(checked) => match setup(&checked).unwrap() {
            Ok(setup) => {
                let mut found = setup.verify(project.targets()).0;

                found.extend(setup.grants(&checked).err().unwrap_or_default());
                found
            }

            Err(problem) => vec![problem],
        },

        Err(problems) => problems,
    };

    let shown = found.iter().map(|problem| (problem.diagnostic.code, project.describe(problem)));

    shown.collect()
}

#[test]
fn every_example_prints_what_it_says() {
    let mut wrong = Vec::new();
    let mut count = 0;

    for chapter in ["types.md", "modules.md", "evaluation.md", "permissions.md", "setups.md"] {
        let fences = fences(&handbook().join(chapter));
        let mut around = HashMap::new();
        let mut section = String::new();

        for (index, fence) in fences.iter().enumerate() {
            if fence.section != section {
                section.clone_from(&fence.section);
                around.clear();
            }

            let Some(info) = fence.info.strip_prefix("keela").map(str::trim) else {
                continue;
            };

            // Other files of the project stand before the main one.
            if let Some(name) = info.strip_suffix(".keela") {
                around.insert(name.replace('/', "."), fence.text.clone());
                continue;
            }

            let text = match info {
                "statements" => format!("fn main() {{\n{}}}\n", fence.text),
                "" | "runs" | "rejected" => fence.text.clone(),
                _ => continue,
            };

            let mut files = around.clone();

            files.insert("main".to_owned(), text);
            count += 1;

            let next = fences.get(index + 1).filter(|next| next.info == "text");
            let wanted = next.map_or("", |next| next.text.as_str());

            let found = match info {
                "runs" => run(&files, keela_host::MEMORY).text,

                "rejected" => problems(&files)
                    .iter()
                    .map(|(_, problem)| problem.replacen("main.keela:", "", 1) + "\n")
                    .collect(),

                // What is only declared has nothing to print, and still has to become code.
                _ => {
                    assert_eq!(problems(&files), [], "{}", fence.place);
                    compiles(&files);
                    continue;
                }
            };

            if found != wanted {
                wrong.push(format!("{}\nsays:\n{found}and should say:\n{wanted}", fence.place));
            }
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(count > 40, "only {count} examples were found");
}

/// What the checker takes, the compiler has to take as well, however strange it is.
#[test]
fn whatever_passes_the_check_becomes_a_program() {
    let mut count = 0;

    for chapter in [
        "types.md",
        "statements.md",
        "expressions.md",
        "declarations.md",
        "permissions.md",
        "setups.md",
    ] {
        let fences = fences(&handbook().join(chapter));

        for fence in fences.iter().filter(|fence| fence.info.starts_with("keela")) {
            let text = if fence.info.contains("statements") {
                format!("fn main() {{\n{}}}\n", fence.text)
            } else {
                fence.text.clone()
            };

            // Without one of its characters, some of the examples mean something else.
            for (index, c) in text.char_indices() {
                let changed = format!("{}{}", &text[..index], &text[index + c.len_utf8()..]);
                let files = HashMap::from([("main".to_owned(), changed)]);
                let Ok(project) = Project::load(&files, "main") else { continue };

                if checked(&project).is_ok() {
                    compiles(&files);
                    count += 1;
                }
            }
        }
    }

    assert!(count > 100, "only {count} programs were compiled");
}

#[test]
fn every_error_of_a_value_is_explained_with_an_example_and_its_fix() {
    let page = include_str!("../../keela-handbook/errors.md");

    let example = |code: Code, fence: &str| {
        let (_, section) = page.split_once(&format!("\n### {}\n", code.text())).unwrap();
        let (_, rest) = section.split_once(fence).unwrap();
        let text = rest.split_once("```").unwrap().0.to_owned();

        HashMap::from([("main".to_owned(), text)])
    };

    for code in [Code::Setup, Code::Calculation, Code::Endless, Code::Memory] {
        let found = problems(&example(code, "```keela fails\n"));

        assert_eq!(found.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [code]);
        assert_eq!(problems(&example(code, "```keela\n")), []);
    }

    let fails = run(&example(Code::Failure, "```keela fails\n"), keela_host::MEMORY).text;
    let works = run(&example(Code::Failure, "```keela\n"), keela_host::MEMORY).text;

    assert_eq!(fails, "main.keela:2:26: There is no name\n");
    assert_eq!(works, "nobody\n");
}
