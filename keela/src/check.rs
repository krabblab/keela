use std::path::{Path, PathBuf};

use keela_compiler::{Grants, Setup, setup};
use keela_host::Targets;
use keela_syntax::{Code, MAX_ERRORS};
use keela_target::{Description, Omission};
use keela_types::{Checked, Problem, Project, checked};

use crate::import::Local;
use crate::report::{Mistake, Report, count};

/// Checks a program with every file it uses, and works out its constants.
///
/// With a target, a setup is compared with that one alone.
pub fn run(file: &Path, target: Option<&str>) -> Report {
    let mut report = Report::new("check");

    let Some(project) = open(file, &mut report) else {
        return report;
    };

    let Ok(target) = chosen(target, &project, &mut report) else {
        return report;
    };

    let Some(checked) = looked_at(file, &project, &mut report) else {
        return report;
    };

    if let Some((setup, mut omitted)) = setup_of(file, &project, &checked, target, &mut report)
        && let Some((_, more)) = grants_of(file, &project, &checked, &setup, &mut report)
    {
        omitted.extend(more);

        report.summary = format!("No mistakes in {}.", count(project.files(), "file"));
        report.omitted = omitted;
    }

    report
}

/// Finds out what the agents may do that a program asks. The report has the mistakes when there are any.
pub fn grants_of(
    file: &Path,
    project: &Project,
    checked: &Checked<'_>,
    setup: &Setup,
    report: &mut Report,
) -> Option<(Grants, Vec<Omission>)> {
    setup.grants(checked).map_err(|problems| add(report, file, project, problems)).ok()
}

/// Finds the target with a name. The report says it when there is none.
pub fn chosen<'p>(
    name: Option<&str>,
    project: &'p Project,
    report: &mut Report,
) -> Result<Option<&'p Description>, ()> {
    name.map(|name| named(name, project)).transpose().map_err(|why| {
        // The damaged one is not always the one that is asked for.
        let why = match report.doubt.take() {
            Some(doubt) => {
                format!("{why}. One of the installed plugins cannot be used: {doubt}")
            }

            None => why,
        };

        report.stop(why);
    })
}

/// Checks the types of a project. The report has its mistakes when there are any.
pub fn looked_at<'p>(
    file: &Path,
    project: &'p Project,
    report: &mut Report,
) -> Option<Checked<'p>> {
    checked(project).map_err(|problems| add(report, file, project, problems)).ok()
}

/// Works out what a project declares, and compares it with one target or with all that it names.
pub fn setup_of(
    file: &Path,
    project: &Project,
    checked: &Checked<'_>,
    target: Option<&Description>,
    report: &mut Report,
) -> Option<(Setup, Vec<Omission>)> {
    let (setup, problems, omitted) = match setup(checked) {
        Ok(Ok(setup)) => {
            let (problems, omitted) = match target {
                Some(target) => setup.verify_for(target),
                None => setup.verify(project.targets()),
            };

            (setup, problems, omitted)
        }

        Ok(Err(problem)) => (Setup::default(), vec![problem], Vec::new()),

        Err(error) => {
            report.stop(error.to_string());

            return None;
        }
    };

    let is_good = problems.is_empty();

    add(report, file, project, problems);

    // What a target leaves out is worth knowing beside the mistakes, too.
    if is_good {
        Some((setup, omitted))
    } else {
        report.omitted = omitted;

        None
    }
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

/// Reads a project, or says why it cannot be read.
pub fn open(file: &Path, report: &mut Report) -> Option<Project> {
    match Project::open_with(file, |folder| Local::new(folder, file)) {
        Ok(project) => {
            // Only a setup needs them. When it does, the mistakes show it.
            let (installed, wrong) = match Targets::open() {
                Ok(targets) => targets.usable(),
                Err(error) => (Vec::new(), Some(error)),
            };

            report.doubt = wrong.map(|error| error.to_string());

            Some(project.for_targets(installed.into_iter().map(|one| one.description).collect()))
        }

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
        // The name can be one that only a plugin knows.
        if matches!(problem.diagnostic.code, Code::UnknownName | Code::BlockKind)
            && let Some(doubt) = report.doubt.take()
        {
            report.stop(doubt);
        }

        let source = project.source(problem.file).expect("a problem belongs to a file");

        // One of a repository is in no folder here, and its name says so.
        let place = if project.is_imported(problem.file) {
            PathBuf::from(source.name())
        } else {
            folder.join(source.name())
        };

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
