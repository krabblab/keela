use std::path::Path;

use keela_compiler::{Compiled, compile, main_of};
use keela_host::{Cache, Options, ProgramError, Usage, Why};
use keela_syntax::tree::ItemKind;
use keela_syntax::{Code, Diagnostic, Span};
use keela_types::{Checked, Id, Problem};

use crate::check;
use crate::report::Report;

/// Compiles a program, and runs it unless it has a mistake.
pub fn run(file: &Path, memory: usize) -> Report {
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

    let compiled = main(&checked).and_then(|main| compile(&checked, main));

    let compiled = match compiled {
        Ok(compiled) => compiled,

        Err(problem) => {
            check::add(&mut report, file, &project, vec![problem]);

            return report;
        }
    };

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

/// Finds the function that a program begins with.
fn main(checked: &Checked<'_>) -> Result<Id, Problem> {
    let problem = |span, message: &str, help: &str| Problem {
        file: 0,
        diagnostic: Diagnostic::new(Code::Start, span, message).with_help(help),
    };

    let Some(id) = main_of(checked) else {
        return Err(problem(
            Span::new(0, 0),
            "nothing here says where the program begins",
            "Write it, as in `fn main() { ... }`",
        ));
    };

    if let ItemKind::Function(function) = &checked.item(id).kind
        && let Some(slot) = function.parameters.iter().find(|slot| slot.default.is_none())
    {
        return Err(problem(
            slot.name.span,
            "nobody gives `main` a value",
            "Remove it, or give it a default",
        ));
    }

    Ok(id)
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
