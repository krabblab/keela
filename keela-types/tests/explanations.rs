//! Every code has an explanation, whose first example causes that error and whose second does not.

use std::collections::{HashMap, HashSet};

use keela_syntax::{Code, Source, format};
use keela_types::{Project, check};

const PAGE: &str = include_str!("../../keela-handbook/errors.md");

/// What Keela says about an example, which can hold several files.
fn codes(example: &str) -> Vec<Code> {
    let mut files = HashMap::new();
    let mut name = "main".to_owned();
    let mut text = String::new();

    for line in example.lines() {
        if let Some(next) = line.strip_prefix("// ").and_then(|line| line.strip_suffix(".keela")) {
            files.insert(std::mem::replace(&mut name, next.to_owned()), std::mem::take(&mut text));
        } else {
            text += line;
            text += "\n";
        }
    }

    files.insert(name, text);

    let project = Project::load(&files, "main").unwrap();
    let mut codes: Vec<_> = check(&project).iter().map(|problem| problem.diagnostic.code).collect();

    codes.dedup();
    codes
}

/// The text between the fences that begin with a line.
fn example<'a>(section: &'a str, fence: &str) -> Option<&'a str> {
    let (_, rest) = section.split_once(fence)?;

    rest.split_once("```").map(|(text, _)| text)
}

#[test]
fn every_code_is_explained_with_an_example_and_its_fix() {
    let sections: HashMap<_, _> =
        PAGE.split("\n### ").skip(1).filter_map(|section| section.split_once('\n')).collect();

    let mut wrong = Vec::new();

    for code in Code::ALL {
        let Some(section) = sections.get(code.text()) else {
            wrong.push(format!("{} has no section", code.text()));

            continue;
        };

        // Files that cannot be read, and code that is too long for a page.
        if code.text().starts_with("K0") || *code == Code::TooMuch {
            continue;
        }

        let (Some(fails), Some(works)) =
            (example(section, "```keela fails\n"), example(section, "```keela\n"))
        else {
            wrong.push(format!("{} lacks an example", code.text()));

            continue;
        };

        // These show only when the code runs, which a test of the runtime does.
        let runs = *code == Code::Setup || code.text().starts_with("K7") && *code != Code::Outside;

        if !runs && codes(fails) != [*code] {
            wrong.push(format!("the example of {} says {:?}", code.text(), codes(fails)));
        }

        if !codes(works).is_empty() {
            wrong.push(format!("the fix of {} says {:?}", code.text(), codes(works)));
        }

        // Only one file is formatted at a time.
        if !works.contains(".keela\n") {
            let source = Source::new("main.keela", works).unwrap();

            assert_eq!(format(&source).as_deref(), Ok(works), "{}", code.text());
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(sections.len(), Code::ALL.len(), "a section explains a code that is not there");
}

#[test]
fn every_code_is_written_once() {
    let texts: HashSet<_> = Code::ALL.iter().map(|code| code.text()).collect();

    assert_eq!(texts.len(), Code::ALL.len());
}
