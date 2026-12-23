//! The text of errors, which people and models repair code from. The examples of the specification
//! show the common ones, and `errors.txt` the others, each after the code that causes it.

use std::collections::HashMap;

use keela_types::{Project, check};

#[test]
fn every_error_says_where_what_and_how_to_fix_it() {
    let cases = include_str!("errors.txt");

    for case in cases.split("\n---\n") {
        let (code, wanted) = case.split_once("\n=>\n").unwrap();
        let files = HashMap::from([("main".to_owned(), format!("{code}\n"))]);
        let project = Project::load(&files, "main").unwrap();

        let found: Vec<_> = check(&project)
            .iter()
            .map(|problem| project.describe(problem).replacen("main.keela:", "", 1))
            .collect();

        assert_eq!(found.join("\n"), wanted.trim_end(), "\n{code}");
    }
}
