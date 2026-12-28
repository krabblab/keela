//! Gives a setup to its agents or takes it away, once somebody agreed.

use std::path::{Path, PathBuf};

use keela_host::{Action, apply, printable, read_up_to, working_folder};

use crate::agree;
use crate::plan::{self, Saved, Wish, Worked};
use crate::report::{Report, count};

/// What somebody agreed to beforehand.
pub struct Answers {
    pub yes: bool,
    pub allow: bool,
}

pub fn run(file: &Path, wish: Wish, saved: Option<&Path>, answers: &Answers) -> Report {
    let mut report = Report::new("apply");

    let Some(path) = saved else {
        if let Some(worked) = plan::work_out(file, &wish, &mut report) {
            finish(worked, None, answers, &mut report);
        }

        return report;
    };

    match read(path) {
        Err(why) => report.stop(why),

        Ok(saved) => {
            let wish = Wish { target: saved.target.clone(), is_home: saved.home, ..wish };
            let file = PathBuf::from(&saved.setup);

            if let Some(worked) = plan::work_out(&file, &wish, &mut report) {
                finish(worked, Some(&saved), answers, &mut report);
            }
        }
    }

    report
}

pub fn remove(file: &Path, wish: &Wish, answers: &Answers) -> Report {
    let mut report = Report::new("remove");

    match plan::work_out_removal(file, wish, &mut report) {
        Ok(worked) => finish(worked, None, answers, &mut report),
        Err(why) => report.stop(why),
    }

    report
}

fn finish(mut worked: Worked, saved: Option<&Saved>, answers: &Answers, report: &mut Report) {
    match change(&mut worked, saved, answers) {
        Ok(()) => {
            worked.is_done = true;
            report.summary = plan::summary(&worked.plan, true);
        }

        Err(why) => report.stop(why),
    }

    report.planned = Some(worked);
}

fn change(worked: &mut Worked, saved: Option<&Saved>, answers: &Answers) -> Result<(), String> {
    if let Some(saved) = saved {
        is_same(saved, &worked.saved)?;
    }

    worked.is_free()?;

    if !worked.plan.missing.is_empty() {
        return Err("a secret has no value here, so nothing was changed".to_owned());
    }

    if worked.has_change() {
        agree(worked, saved.is_some(), answers)?;
    }

    // Also without a change, because the record can have to say something else.
    apply(&worked.root, &worked.plan, &mut worked.ownership).map_err(|error| error.to_string())
}

/// Asks about the changes, and once more about what can run. Whoever has a saved plan read it already.
fn agree(worked: &mut Worked, is_saved: bool, answers: &Answers) -> Result<(), String> {
    if !answers.yes && !is_saved {
        let shown = format!("{}{}\n", plan::text(worked), plan::summary(&worked.plan, false));

        match agree::change(&shown, "Make these changes?") {
            Some(true) => worked.is_shown = true,
            Some(false) => return Err("nothing was changed, because you did not agree".to_owned()),

            None => {
                return Err(
                    "nobody is here to agree, so nothing was changed. Add `--yes` if the changes \
                            are right"
                        .to_owned(),
                );
            }
        }
    }

    let able = plan::abilities_of(&worked.plan, |action| action != Action::Remove);

    if answers.allow || able.is_empty() {
        return Ok(());
    }

    let shown = format!("This can run or be reached from now on, with your rights:\n{able}");

    let question = format!("Allow {}?", count(able.lines().count(), "thing"));

    match agree::change(&shown, &question) {
        Some(true) => Ok(()),
        Some(false) => Err("nothing was changed, because you did not allow it".to_owned()),

        None => {
            Err("the setup has something that can run, and nobody is here to agree. Nothing was \
                     changed. Read `keela plan`, and add `--allow` if it is right"
                .to_owned())
        }
    }
}

fn read(path: &Path) -> Result<Saved, String> {
    let shown = printable(&path.display().to_string());

    let text = read_up_to(path, plan::MOST_BYTES)
        .map_err(|error| format!("cannot read {shown}: {error}"))?
        .unwrap_or_default();

    let saved: Saved = serde_json::from_slice(&text).map_err(|_| {
        format!("{shown} is no plan of this Keela. Make one with `keela plan --output`")
    })?;

    if saved.plan != plan::VERSION {
        return Err(format!("{shown} is a plan of another Keela. Make it again"));
    }

    // A plan is for one place, and nobody should find out afterwards that it was another one.
    if !saved.home {
        let here = working_folder().map_err(|error| format!("cannot use this folder: {error}"))?;

        if here.display().to_string() != saved.root {
            return Err(format!(
                "{shown} is for the folder {}. Go there first",
                printable(&saved.root)
            ));
        }
    }

    Ok(saved)
}

/// Whether a plan is still right, or else what is different.
fn is_same(saved: &Saved, now: &Saved) -> Result<(), String> {
    if saved == now {
        return Ok(());
    }

    let files = saved.files.keys().chain(now.files.keys());
    let file = files.into_iter().find(|path| saved.files.get(*path) != now.files.get(*path));

    let what = if saved.keela != now.keela {
        "Keela has another version".to_owned()
    } else if saved.source != now.source {
        "the setup is different".to_owned()
    } else if saved.plugins != now.plugins {
        "a plugin is different".to_owned()
    } else if saved.missing != now.missing {
        "a secret has a value now, or has none any more".to_owned()
    } else if let Some(file) = file {
        format!("{} or a secret in it is different", printable(file))
    } else {
        "something is different".to_owned()
    };

    Err(format!("{what} since the plan was made, so nothing was changed. Make the plan again"))
}
