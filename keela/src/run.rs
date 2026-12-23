use std::path::Path;

use keela_compiler::{Compiled, compile};
use keela_host::{Cache, Options, ProgramError, Usage, Why};

use crate::report::Report;
use crate::{agree, check};

/// Compiles a program, and runs it unless it has a mistake.
pub fn run(file: &Path, memory: usize, is_allowed: bool) -> Report {
    let mut report = Report::new("run");

    let Some(project) = check::open(file, &mut report) else {
        return report;
    };

    let checked = match keela_types::checked(&project) {
        Ok(checked) => checked,

        Err(problems) => {
            check::add(&mut report, file, &project, problems);

            return report;
        }
    };

    let compiled = match compile(&checked) {
        Ok(compiled) => compiled,

        Err(problem) => {
            check::add(&mut report, file, &project, vec![problem]);

            return report;
        }
    };

    if !is_allowed && let Err(why) = agree::ask(file, compiled.permissions()) {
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
