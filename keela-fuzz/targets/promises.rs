//! What is true for any text that claims to be Keela. The tests of `keela-types` use it as well, so
//! every change is searched for a short while.

use std::collections::HashMap;

use keela_syntax::{FormatError, MAX_ERRORS, Source, format, parse};
use keela_types::{Project, check};

/// Reads, formats, and checks a program. A line such as `// other.keela` begins another file of it.
///
/// # Panics
///
/// When Keela breaks a promise.
pub fn hold(text: &str) {
    let mut files = HashMap::new();
    let mut name = "main";
    let mut start = 0;
    let mut end = 0;

    for line in text.split_inclusive('\n') {
        let next = line.trim_end().strip_prefix("// ").and_then(|line| line.strip_suffix(".keela"));

        if let Some(next) = next {
            files.insert(name.to_owned(), text[start..end].to_owned());
            name = next;
            start = end + line.len();
        }

        end += line.len();
    }

    files.insert(name.to_owned(), text[start..].to_owned());

    for text in files.values() {
        read(text);
    }

    if let Ok(project) = Project::load(&files, "main") {
        let problems = check(&project);

        assert!(problems.len() <= MAX_ERRORS, "there are more errors than anybody reads");

        for problem in &problems {
            project.describe(problem);
        }
    }
}

fn read(text: &str) {
    let Ok(source) = Source::new("main.keela", text) else { return };

    let parsed = parse(&source);

    assert!(parsed.errors.len() <= MAX_ERRORS, "there are more errors than anybody reads");

    for error in &parsed.errors {
        let span = error.span;

        assert!(text.get(span.start..span.end).is_some(), "an error points at no text");
    }

    match format(&source) {
        Err(FormatError::TooLarge) => {}
        Err(FormatError::Changed) => panic!("formatting changes the meaning"),
        Err(FormatError::Mistakes(errors)) => assert!(!errors.is_empty()),

        Ok(once) => {
            let again = Source::new("main.keela", once.as_str()).unwrap();

            assert_eq!(format(&again).as_ref(), Ok(&once), "formatting twice changes it again");
        }
    }
}
