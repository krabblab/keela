//! Notes which folders of agents are really somewhere else, for this user alone.

use std::path::Path;

use keela_host::{Ownership, Targets, home, printable, real, usual_path};
use keela_target::{Scope, is_inside};
use serde::Serialize;

use crate::plan::INTERRUPTED;
use crate::report::Report;

/// A folder by its usual path in the home, and where it really is.
#[derive(Serialize)]
pub struct Moved {
    pub folder: String,
    pub path: String,
}

impl From<(&str, &str)> for Moved {
    fn from((folder, path): (&str, &str)) -> Self {
        Self { folder: folder.to_owned(), path: path.to_owned() }
    }
}

pub fn add(folder: &str, path: &Path) -> Report {
    let mut report = Report::new("folder add");

    match note(folder, path) {
        Err(why) => report.stop(why),

        Ok((moved, old)) => {
            let instead = old
                .filter(|old| *old != moved.path)
                .map(|old| format!(" instead of {}", printable(&old)))
                .unwrap_or_default();

            report.summary = format!(
                "Keela reads and writes there{instead} when a setup with `--home` has something in {}.",
                printable(&moved.folder)
            );

            report.folders = Some(vec![moved]);
        }
    }

    report
}

fn note(folder: &str, path: &Path) -> Result<(Moved, Option<String>), String> {
    let folder = usual(folder)?;
    let shown = printable(&path.display().to_string());
    let home = home().ok_or(NO_HOME)?;

    if !is_used(folder)? {
        return Err(format!(
            "no installed target has a folder {} in your home. `keela target list` shows the targets",
            printable(folder)
        ));
    }

    let real_path = real(path).map_err(|error| format!("cannot find {shown}: {error}"))?;

    if !real_path.is_dir() {
        return Err(format!("{shown} is no folder that is there"));
    }

    let mut ownership = open(&home)?;

    let at = usual_path(&home, ownership.elsewhere(), folder);
    let is_link = at.symlink_metadata().is_ok_and(|found| found.is_symlink());
    let leads_to = real(&at).ok();

    if is_link && leads_to.as_ref() != Some(&real_path) {
        let leads_to = leads_to.unwrap_or_default();

        return Err(format!(
            "{} is a link to {}, so its agent does not look in {shown}",
            printable(folder),
            printable(&leads_to.display().to_string())
        ));
    }

    if !is_link && leads_to.as_ref() == Some(&real_path) {
        return Err(format!("{shown} is its usual place already"));
    }

    let path = real_path.to_str().ok_or_else(|| format!("{shown} has a path that is no text"))?;
    let old = ownership.place(folder, Some(path.to_owned())).map_err(|error| error.to_string())?;

    Ok((Moved::from((folder, path)), old))
}

/// Lists them, also when another Keela changes something right now.
pub fn list() -> Report {
    let mut report = Report::new("folder list");

    let folders = home()
        .ok_or_else(|| NO_HOME.to_owned())
        .and_then(|home| Ownership::only_elsewhere(&home).map_err(|error| error.to_string()));

    match folders {
        Err(why) => report.stop(why),

        Ok(folders) => {
            if folders.is_empty() {
                report.summary =
                    "Every folder is in its usual place. `keela folder add FOLDER PATH` says that one is \
                     somewhere else."
                        .to_owned();
            }

            let moved = folders.iter().map(|(folder, path)| Moved::from((&**folder, &**path)));

            report.folders = Some(moved.collect());
        }
    }

    report
}

pub fn remove(folder: &str) -> Report {
    let mut report = Report::new("folder remove");

    match usual(folder).and_then(|folder| Ok((folder, change_back(folder)?))) {
        Err(why) => report.stop(why),

        Ok((folder, Some(old))) => {
            report.summary = format!(
                "Keela takes {} in your home again. Everything in {} is still there.",
                printable(folder),
                printable(&old)
            );
        }

        Ok((folder, None)) => report.stop(format!(
            "{} is in its usual place. `keela folder list` shows the others",
            printable(folder)
        )),
    }

    report
}

const NO_HOME: &str = "nothing says where your home folder is. Set `HOME`";

/// The folder below the home, as people write it: with `~/` or without, and with a slash at the end or without.
fn usual(folder: &str) -> Result<&str, String> {
    let below = folder.strip_prefix("~/").unwrap_or(folder).trim_end_matches('/');

    if is_inside(below) {
        Ok(below)
    } else {
        Err(format!("{} is no folder in your home. Write it as in `.claude`", printable(folder)))
    }
}

/// Whether an installed target has something in a folder, or the folder is one of many in a place of it, as that of a skill.
fn is_used(folder: &str) -> Result<bool, String> {
    let installed =
        Targets::open().and_then(|targets| targets.list()).map_err(|error| error.to_string())?;

    let mut places = installed
        .iter()
        .flat_map(|one| one.description.places.iter().chain(&one.description.reads));

    Ok(places.any(|place| {
        let has = |outer: &str, inner: &str| {
            inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'))
        };

        let is_in = place.path.strip_suffix('/').is_some_and(|place| has(place, folder));

        place.scope == Scope::Home && (is_in || has(folder, &place.path))
    }))
}

fn change_back(folder: &str) -> Result<Option<String>, String> {
    let home = home().ok_or(NO_HOME)?;

    open(&home)?.place(folder, None).map_err(|error| error.to_string())
}

fn open(home: &Path) -> Result<Ownership, String> {
    let ownership = Ownership::open(home).map_err(|error| error.to_string())?;

    // Its files have to go back to where they were.
    if ownership.is_interrupted() { Err(INTERRUPTED.to_owned()) } else { Ok(ownership) }
}
