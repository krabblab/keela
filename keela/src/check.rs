use std::path::Path;

use keela_compiler::{Setup, setup};
use keela_host::Targets;
use keela_syntax::MAX_ERRORS;
use keela_target::Description;
use keela_types::{Problem, Project, checked};

use crate::report::{Mistake, Report, count};

/// Checks a program with every file it uses, and works out its constants.
///
/// With a target, a setup is compared with that one alone.
pub fn run(file: &Path, target: Option<&str>) -> Report {
    let mut report = Report::new("check");

    let Some(project) = open(file, &mut report) else {
        return report;
    };

    // Then it needs the plugins, whatever the source says.
    if target.is_some()
        && let Err(error) = Targets::open().and_then(|targets| targets.list())
    {
        report.stop(error.to_string());

        return report;
    }

    let target = match target.map(|name| named(name, &project)).transpose() {
        Ok(target) => target,

        Err(why) => {
            report.stop(why);

            return report;
        }
    };

    let compare = |setup: &Setup| match target {
        Some(target) => setup.verify_for(target),
        None => setup.verify(project.targets()),
    };

    let mut omitted = Vec::new();

    let problems = match checked(&project).map(|checked| setup(&checked)) {
        Ok(Ok(Ok(setup))) => {
            let (problems, found) = compare(&setup);

            omitted = found;
            problems
        }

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

    report.omitted = omitted;

    report
}

fn named<'p>(name: &str, project: &'p Project) -> Result<&'p Description, String> {
    let targets = project.targets();

    targets.iter().find(|target| target.name == name).ok_or_else(|| {
        format!(
            "no plugin for the target `{name}` is installed. Install one with `keela target add \
             PROGRAM`. `keela target list` shows what is there"
        )
    })
}

/// Whether a project can have something for a target. It may say yes too often, but never no by mistake.
fn names_targets(project: &Project) -> bool {
    let mut sources = (0..project.files()).filter_map(|file| project.source(file));

    sources.any(|source| source.text().contains("targets") || source.text().contains("Target"))
}

/// Reads a project, or says why it cannot be read.
pub fn open(file: &Path, report: &mut Report) -> Option<Project> {
    match Project::open(file) {
        Ok(project) => match Targets::open().and_then(|targets| targets.list()) {
            Ok(installed) => {
                let targets = installed.into_iter().map(|one| one.description).collect();

                Some(project.for_targets(targets))
            }

            // Whatever is wrong with the plugins, only a setup needs them.
            Err(_) if !names_targets(&project) => Some(project),

            Err(error) => {
                report.stop(error.to_string());

                None
            }
        },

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
