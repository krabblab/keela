use std::path::Path;

use keela_compiler::setup;
use keela_syntax::MAX_ERRORS;
use keela_types::{Problem, Project, checked};

use crate::report::{Mistake, Report, count};

/// Checks a program with every file it uses, and works out its constants.
pub fn run(file: &Path) -> Report {
    let mut report = Report::new("check");

    let Some(project) = open(file, &mut report) else {
        return report;
    };

    let problems = match checked(&project).map(|checked| setup(&checked)) {
        Ok(Ok(Ok(setup))) => setup.verify(project.targets()).0,
        Ok(Ok(Err(problem))) => vec![problem],
        Err(problems) => problems,

        Ok(Err(error)) => {
            report.stop(error.to_string());

            return report;
        }
    };

    add(&mut report, file, &project, problems);

    if report.mistakes.is_empty() {
        report.summary = format!("No mistakes in {}.", count(project.files(), "file"));
    }

    report
}

/// Reads a project, or says why it cannot be read.
pub fn open(file: &Path, report: &mut Report) -> Option<Project> {
    match Project::open(file) {
        Ok(project) => Some(project),

        Err(error) => {
            report.fail(file, error.code(), error.to_string());

            None
        }
    }
}

/// Adds mistakes in the files of a project.
pub fn add(report: &mut Report, file: &Path, project: &Project, problems: Vec<Problem>) {
    let folder = file.parent().unwrap_or(Path::new(""));

    for problem in problems {
        let source = project.source(problem.file).expect("a problem belongs to a file");
        let place = folder.join(source.name());

        report.mistakes.push(Mistake::new(&place, source, problem.diagnostic));
    }

    report.is_complete = project.is_read() && report.mistakes.len() < MAX_ERRORS;
    report.is_cut = report.mistakes.len() >= MAX_ERRORS;

    if !project.is_read() {
        report.summary = match report.mistakes.len() {
            1 => "Types are checked once it is fixed.".to_owned(),
            _ => "Types are checked once these are fixed.".to_owned(),
        };
    }
}
