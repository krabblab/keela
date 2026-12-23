use std::path::Path;

use keela_compiler::{Compiled, compile};
use keela_host::{Cache, Options, ProgramError, Usage, Why};
use keela_types::Project;

use crate::report::Report;
use crate::{agree, check, import};

/// Compiles a program, and runs it unless it has a mistake.
pub fn run(file: &Path, memory: usize, is_allowed: bool) -> Report {
    let mut report = Report::new("run");

    let Some(project) = check::open(file, &mut report) else {
        return report;
    };

    let Some(compiled) = compiled(file, &project, &mut report) else {
        return report;
    };

    let agreed = if is_allowed {
        Ok(())
    } else {
        import::origins(file, &project)
            .and_then(|origins| agree::ask(file, compiled.permissions(), &origins))
    };

    if let Err(why) = agreed {
        report.stop(why);

        return report;
    }

    match start(&compiled, memory) {
        // Whoever read the output has seen enough.
        Ok(_) => {}

        Err(ProgramError::Stopped { stop, .. }) if stop.why == Why::Unread => {}

        Err(ProgramError::Stopped { stop, line }) => match compiled.problem(&stop) {
            Some(problem) => check::add(&mut report, file, &project, vec![problem]),
            None => report.stop(line),
        },

        Err(error) => report.stop(error.to_string()),
    }

    report.has_run = true;

    report
}

/// Compiles a program, or says which mistake it has.
pub fn compiled(file: &Path, project: &Project, report: &mut Report) -> Option<Compiled> {
    let compiled = keela_types::checked(project)
        .and_then(|checked| compile(&checked).map_err(|problem| vec![problem]));

    compiled.map_err(|problems| check::add(report, file, project, problems)).ok()
}

fn start(compiled: &Compiled, memory: usize) -> Result<Usage, ProgramError> {
    let options = || Options { memory, ..Options::default() };

    let source = compiled.bytes();
    let cache = Cache::open();

    if let Some(ended) = cache.as_ref().and_then(|cache| cache.run(&source, options)) {
        return ended;
    }

    let internal = |error: &dyn std::fmt::Display| ProgramError::Start(error.to_string());
    let native = compiled.native().map_err(|error| internal(&error))?;

    if let Some(cache) = cache {
        cache.keep(&source, &native.bytes().map_err(|error| internal(&error))?);
    }

    native.run(options())
}
