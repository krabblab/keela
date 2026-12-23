use std::path::Path;

use keela_syntax::MAX_ERRORS;
use keela_types::{Project, check};

use crate::report::{Mistake, Report, count};

/// Checks a program with every file it uses.
pub fn run(file: &Path) -> Report {
    let mut report = Report::new("check");

    let project = match Project::open(file) {
        Ok(project) => project,

        Err(error) => {
            report.fail(file, error.code(), error.to_string());

            return report;
        }
    };

    let folder = file.parent().unwrap_or(Path::new(""));

    for problem in check(&project) {
        let source = project.source(problem.file).expect("a problem belongs to a file");
        let place = folder.join(source.name());

        report.mistakes.push(Mistake::new(&place, source, problem.diagnostic));
    }

    report.is_complete = project.is_read() && report.mistakes.len() < MAX_ERRORS;
    report.is_cut = report.mistakes.len() >= MAX_ERRORS;

    report.summary = match report.mistakes.len() {
        0 => format!("No mistakes in {}.", count(project.files(), "file")),
        1 if !project.is_read() => "Types are checked once it is fixed.".to_owned(),
        _ if !project.is_read() => "Types are checked once these are fixed.".to_owned(),
        _ => String::new(),
    };

    report
}
