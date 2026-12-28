//! Installs, lists, removes, and tries the plugins of targets.

use std::path::{Path, PathBuf};

use keela_host::{Candidate, Fixtures, Installed, Plugin, Targets, examine, is_checksum, real};

use keela_target::Description;

use crate::report::{Report, count};
use crate::{agree, shipped};

/// A checksum as somebody writes it.
pub fn checksum(text: &str) -> Result<String, String> {
    let text = text.trim().to_ascii_lowercase();

    if is_checksum(&text) {
        Ok(text)
    } else {
        Err("a SHA-256 has 64 digits from 0 to 9 and a to f".to_owned())
    }
}

/// Installs a plugin once the user trusts it. Nothing of it runs before that.
pub fn add(program: &Path, sha256: Option<&str>, is_trusted: bool) -> Report {
    let mut report = Report::new("target add");

    if let Err(why) = install(program, sha256, is_trusted, &mut report) {
        report.stop(why);
    }

    report
}

fn install(
    program: &Path,
    sha256: Option<&str>,
    is_trusted: bool,
    report: &mut Report,
) -> Result<(), String> {
    let program = &shipped::program_for(program)?;
    let candidate = Candidate::read(program).map_err(|error| error.to_string())?;

    if let Some(wanted) = sha256
        && wanted != candidate.sha256
    {
        return Err(format!(
            "{} is another file than the one you want. Its checksum is {}. Get it again from its author",
            program.display(),
            candidate.sha256
        ));
    }

    if !is_trusted {
        agree::trust(&real(program).unwrap_or_else(|_| program.to_owned()), &candidate.sha256)?;
    }

    // Somebody who trusts a program does not expect that it takes the place of another one.
    let replaces = |new: &Description, old: &Description| is_trusted || agree::replace(new, old);

    let (installed, old) = Targets::open()
        .and_then(|targets| targets.install(&candidate, replaces))
        .map_err(|error| error.to_string())?;

    let name = &installed.description.name;

    let instead = old.as_ref().map_or_else(String::new, |old| {
        format!(" instead of {} {}", old.description.title, old.description.version)
    });

    report.summary =
        format!("It is installed{instead}. A setup names it as in `targets = [{name}]`.");

    report.targets = Some(vec![installed]);
    report.replaced = old;

    Ok(())
}

/// Lists what is installed, and says when somebody changed one of them.
pub fn list() -> Report {
    let mut report = Report::new("target list");

    let listed = Targets::open().and_then(|targets| {
        let installed = targets.list()?;
        let changed = installed.iter().find_map(|one| targets.plugin(one).err());

        Ok((installed, changed))
    });

    match listed {
        Ok((installed, changed)) => {
            if let Some(changed) = changed {
                report.stop(changed.to_string());
            }

            let (available, updates) = shipped::compare(&installed);

            report.summary = offer(&installed, &available, &updates);
            report.targets = Some(installed);
            report.available = Some(available);
            report.updates = Some(updates);
        }

        Err(error) => report.stop(error.to_string()),
    }

    report
}

/// Says what somebody could install, and how.
fn offer(installed: &[Installed], available: &[String], updates: &[String]) -> String {
    let mut lines = Vec::new();

    if installed.is_empty() {
        lines.push("No plugin is installed.".to_owned());
    }

    if !updates.is_empty() {
        lines.push(format!(
            "Keela now comes with another version for {}. Take it with `keela target add {}`.",
            updates.join(", "),
            updates[0]
        ));
    }

    if !available.is_empty() {
        lines.push(format!(
            "Keela comes with plugins for {}. Install one with `keela target add {}`.",
            available.join(", "),
            available[0]
        ));
    } else if installed.is_empty() {
        lines.push("Install one with `keela target add PROGRAM`.".to_owned());
    }

    lines.join("\n")
}

pub fn remove(name: &str) -> Report {
    let mut report = Report::new("target remove");

    match Targets::open().and_then(|targets| targets.remove(name)) {
        Ok(Some(title)) => report.summary = format!("{title} is removed."),

        Ok(None) => report.stop(format!(
            "no plugin for the target `{name}` is installed. `keela target list` shows what is there"
        )),

        Err(error) => report.stop(error.to_string()),
    }

    report
}

/// Asks a plugin everything that Keela can ask one.
pub fn test(
    program: PathBuf,
    arguments: Vec<String>,
    fixtures: Option<&Path>,
    is_recording: bool,
) -> Report {
    let mut report = Report::new("target test");

    let fixtures = match fixtures.map(|folder| Fixtures::open(folder, is_recording)).transpose() {
        Ok(fixtures) => fixtures,

        Err(why) => {
            report.stop(why);
            return report;
        }
    };

    // It runs in another folder, where a path from here leads nowhere. A plain name is looked up.
    let is_path = program.components().count() > 1 || program.is_file();
    let program = if is_path { std::path::absolute(&program).unwrap_or(program) } else { program };

    // The same holds for a script that the program runs.
    let arguments = arguments.into_iter().map(|argument| {
        let path = Path::new(&argument);
        let whole = path.is_file().then(|| std::path::absolute(path).ok()).flatten();

        whole.and_then(|path| path.into_os_string().into_string().ok()).unwrap_or(argument)
    });

    match examine(&Plugin::new(program, arguments.collect()), fixtures.as_ref()) {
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
