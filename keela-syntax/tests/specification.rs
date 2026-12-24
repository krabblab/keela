//! Runs every example of the language specification, so the documented language and the real one
//! cannot drift apart.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use keela_syntax::{Source, parse};

mod examples;

use examples::{Fence, fences, handbook};

fn chapters() -> Vec<Fence> {
    let mut paths: Vec<_> =
        std::fs::read_dir(handbook()).unwrap().map(|entry| entry.unwrap().path()).collect();

    paths.sort();
    paths.push(handbook().join("../../README.md"));
    paths.iter().flat_map(|path| fences(path)).collect()
}

/// What Keela says about an example, one error on each line.
fn errors(fence: &Fence) -> String {
    let inside = fence.info.contains("statements");

    // Statements stand inside a function, whose line does not count.
    let text =
        if inside { format!("fn main() {{\n{}}}\n", fence.text) } else { fence.text.clone() };

    let source = Source::new("example.keela", text).unwrap();
    let parsed = parse(&source);

    parsed
        .errors
        .iter()
        .map(|error| {
            let line = source.position(error.span.start).line;

            let shown = if inside { line - 1 } else { line };

            let place = format!("example.keela:{line}:");

            error.describe(&source).replacen(&place, &format!("{shown}:"), 1) + "\n"
        })
        .collect()
}

#[test]
fn every_example_does_what_it_says() {
    let fences = chapters();

    let mut wrong = Vec::new();
    let mut count = 0;

    for (index, fence) in fences.iter().enumerate() {
        if fence.info != "keela" && !fence.info.starts_with("keela ") {
            continue;
        }

        count += 1;

        let wanted = if fence.info.ends_with("fails") {
            let next = fences.get(index + 1).filter(|next| next.info == "text");
            next.map_or("the example needs a `text` block with its errors", |next| &next.text)
        } else {
            ""
        };

        let found = errors(fence);

        if found != wanted {
            wrong.push(format!("{}\nsays:\n{found}and should say:\n{wanted}", fence.place));
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(count > 60, "only {count} examples were found");
}

#[test]
fn every_rule_of_the_grammar_is_defined_once_used_and_shown() {
    let fences = chapters();
    let mut defined = BTreeSet::new();
    let mut used = BTreeSet::from(["file".to_owned()]);

    for fence in fences.iter().filter(|fence| fence.info == "ebnf") {
        for line in fence.text.lines() {
            let rule = match line.split_once(" = ") {
                Some((name, rule)) if !name.starts_with(' ') => {
                    assert!(
                        defined.insert(name.to_owned()),
                        "{} defines {name} again",
                        fence.place
                    );
                    rule
                }

                _ => line,
            };

            // What stands in quotes is written as it is, and names no rule.
            let rule = rule.replace("'\"'", "").replace("'\"\"\"'", "");

            for part in rule.split('"').step_by(2) {
                let names = part.split(|c: char| !c.is_ascii_lowercase() && c != '-');

                used.extend(names.filter(|name| !name.is_empty()).map(str::to_owned));
            }
        }

        let shown = fences
            .iter()
            .any(|other| other.section == fence.section && other.info.starts_with("keela"));

        assert!(shown, "{} has rules without an example in \"{}\"", fence.place, fence.section);
    }

    for explained in ["character", "new-line", "separator"] {
        assert!(used.remove(explained), "nothing uses {explained}");
    }

    assert_eq!(defined, used, "the rules that are defined, and those that are used");
}

/// Every page below a folder.
fn pages(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());

    entries
        .flat_map(|path| if path.is_dir() { pages(&path) } else { vec![path] })
        .filter(|path| path.extension().is_some_and(|ending| ending == "md"))
        .collect()
}

/// Programs could hand work to an agent once, with `ask`. The word means nothing any more.
#[test]
fn no_page_says_that_a_program_asks_an_agent() {
    let pages = pages(&handbook().join(".."));

    assert!(pages.len() > 20, "only {} pages were found", pages.len());

    for page in pages {
        let text = std::fs::read_to_string(&page).unwrap();

        for old in
            ["`ask`", "`ask ", "= ask ", "(ask ", "if ask ", "ask reviewer", "Asking An Agent"]
        {
            assert!(!text.contains(old), "{} has {old:?}", page.display());
        }
    }
}

#[test]
fn an_example_that_is_cut_anywhere_never_ends_in_a_panic() {
    for fence in chapters().iter().filter(|fence| fence.info.starts_with("keela")) {
        let text = &fence.text;

        for (index, c) in text.char_indices() {
            for cut in [&text[..index], &text[index..]] {
                parse(&Source::new("cut.keela", cut).unwrap());
            }

            let without = format!("{}{}", &text[..index], &text[index + c.len_utf8()..]);

            parse(&Source::new("cut.keela", without).unwrap());
        }
    }
}
