//! Tries the plugins of targets.

use std::path::{Path, PathBuf};

use keela_host::{Plugin, examine};

use crate::report::{Report, count};

/// Asks a plugin everything that Keela can ask one.
pub fn test(program: PathBuf, arguments: Vec<String>) -> Report {
    let mut report = Report::new("target test");

    // It runs in another folder, where a path from here leads nowhere. A plain name is looked up.
    let is_path = program.components().count() > 1 || program.is_file();
    let program = if is_path { std::path::absolute(&program).unwrap_or(program) } else { program };

    // The same holds for a script that the program runs.
    let arguments = arguments.into_iter().map(|argument| {
        let path = Path::new(&argument);
        let whole = path.is_file().then(|| std::path::absolute(path).ok()).flatten();

        whole.and_then(|path| path.into_os_string().into_string().ok()).unwrap_or(argument)
    });

    match examine(&Plugin::new(program, arguments.collect())) {
        Ok(requirements) => {
            let missed = requirements.iter().filter(|one| one.failure.is_some()).count();

            report.summary = if missed == 0 {
                "The plugin meets every requirement.".to_owned()
            } else {
                format!("{} not met.", count(missed, "requirement"))
            };

            report.requirements = requirements;
        }

        Err(error) => report.stop(format!("no folder can be made to try it in: {error}")),
    }

    report
}
