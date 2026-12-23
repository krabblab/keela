//! Tries the plugins of targets.

use std::path::PathBuf;

use keela_host::{Plugin, examine};

use crate::report::{Report, count};

/// Asks a plugin everything that Keela can ask one.
pub fn test(program: PathBuf, arguments: Vec<String>) -> Report {
    let mut report = Report::new("target test");

    // It runs in another folder, where a path from here leads nowhere. A plain name is looked up.
    let is_path = program.components().count() > 1 || program.is_file();
    let program = if is_path { std::path::absolute(&program).unwrap_or(program) } else { program };

    match examine(&Plugin::new(program, arguments)) {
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
