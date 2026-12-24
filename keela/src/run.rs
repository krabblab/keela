use std::path::Path;

use keela_compiler::{Compiled, compile, setup};
use keela_host::{Agents, Cache, Options, ProgramError, Usage, Why};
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

    // The program gets these and no others, however long somebody thinks about them.
    let agents = Agents::find(&compiled.permissions().ask);

    let agreed = agree::chosen(compiled.permissions(), &agents).and_then(|chosen| {
        if is_allowed {
            return Ok(());
        }

        let origins = import::origins(file, &project)?;

        agree::ask(file, compiled.permissions(), &agents, &chosen, &origins)
    });

    if let Err(why) = agreed {
        report.stop(why);

        return report;
    }

    match start(&compiled, memory, &agents) {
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

/// Compiles a program together with what its agents may do, or says which mistake it has.
pub fn compiled(file: &Path, project: &Project, report: &mut Report) -> Option<Compiled> {
    let checked = check::looked_at(file, project, report)?;

    let mut compiled = compile(&checked)
        .map_err(|problem| check::add(report, file, project, vec![problem]))
        .ok()?;

    // Working out all constants takes a moment, and only who asks an agent needs it.
    if !checked.asks().is_empty() {
        let setup = match setup(&checked) {
            Ok(Ok(setup)) => setup,

            Ok(Err(problem)) => {
                check::add(report, file, project, vec![problem]);

                return None;
            }

            Err(error) => {
                report.stop(error.to_string());

                return None;
            }
        };

        let (grants, _) = check::grants_of(file, project, &checked, &setup, report)?;

        compiled.show(grants);
    }

    Some(compiled)
}

fn start(compiled: &Compiled, memory: usize, agents: &Agents) -> Result<Usage, ProgramError> {
    let options = || Options { memory, agents: Some(agents.clone()), ..Options::default() };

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
