//! Gives a setup to its agents or takes it away, once somebody agreed.

use std::path::{Path, PathBuf};

use keela_host::{Installing, apply, printable, read_up_to, working_folder};
use keela_target::Omission;

use crate::install::Step;
use crate::look::{self, Branch};
use crate::plan::{self, Kept, Saved, Wish, Worked};
use crate::report::{Report, count, left_out};
use crate::take::Program;
use crate::{agree, install, take};

/// What somebody agreed to beforehand.
pub struct Answers {
    pub yes: bool,
    pub allow: bool,
    pub install: bool,
}

pub fn run(file: &Path, wish: Wish, saved: Option<&Path>, answers: &Answers) -> Report {
    let mut report = Report::new("apply");

    let Some(path) = saved else {
        if let Some(worked) = plan::work_out(file, &wish, &mut report) {
            finish(worked, &wish, None, answers, &mut report);
        }

        return report;
    };

    match read(path) {
        Err(why) => report.stop(why),

        Ok(saved) => {
            let wish = Wish {
                target: saved.target.clone(),
                is_home: saved.home,
                overwrite: saved.overwrite.clone(),
                replace: saved.replace.clone(),
                is_files_only: saved.files_only,

                versions: saved
                    .installs
                    .iter()
                    .filter_map(|one| Some((one.target.clone(), one.version.clone()?)))
                    .collect(),

                ..wish
            };

            let file = PathBuf::from(&saved.setup);

            if let Some(worked) = plan::work_out(&file, &wish, &mut report) {
                finish(worked, &wish, Some(&saved), answers, &mut report);
            }
        }
    }

    report
}

pub fn remove(file: &Path, wish: &Wish, answers: &Answers) -> Report {
    let mut report = Report::new("remove");

    match plan::work_out_removal(file, wish, &mut report) {
        Ok(worked) => {
            let source = worked.place.source.clone();

            finish(worked, wish, None, answers, &mut report);

            if report.planned.as_ref().is_some_and(|worked| worked.is_done) {
                for line in take::stays(&source, wish.target.as_deref()) {
                    report.summary.push('\n');
                    report.summary.push_str(&line);
                }
            }
        }

        Err(why) => report.stop(why),
    }

    report
}

fn finish(
    mut worked: Worked,
    wish: &Wish,
    saved: Option<&Saved>,
    answers: &Answers,
    report: &mut Report,
) {
    match change(&mut worked, wish, saved, answers, &report.omitted) {
        Ok(()) => {}
        Err(why) => report.stop(why),
    }

    if worked.is_done {
        let said = worked.programs.iter().flat_map(|program| &program.said).cloned();

        let advice = install::advice(&worked.installs, worked.place.installs.as_ref());

        report.summary = std::iter::once(plan::summary_of(&worked))
            .chain(said)
            .chain(advice)
            .collect::<Vec<_>>()
            .join("\n");
    }

    report.planned = Some(worked);
}

fn change(
    worked: &mut Worked,
    wish: &Wish,
    saved: Option<&Saved>,
    answers: &Answers,
    omitted: &[Omission],
) -> Result<(), String> {
    if let Some(saved) = saved {
        is_same(saved, &worked.saved)?;
    }

    worked.is_free()?;

    if !worked.plan.missing.is_empty() {
        return Err("a secret has no value here, so nothing was changed".to_owned());
    }

    // `--yes` is about the plan as it is, and there an edit stays.
    if !answers.yes && saved.is_none() {
        choose(worked, wish)?;
    }

    if let Some(target) = wish.replace.iter().find(|target| !worked.is_about_program(target)) {
        return Err(format!(
            "this setup neither installs a program for `{}` nor gives it a file",
            printable(target)
        ));
    }

    // At a terminal, the question below is about it, too.
    if answers.yes || saved.is_some() {
        let is_silent =
            |one: &&Program| one.takes_over.is_some() && !wish.replace.contains(&one.target);

        if let Some(Program { target, title, .. }) = worked.programs.iter().find(is_silent) {
            return Err(format!(
                "{title} is set up already, and not by this setup, so nothing was changed. Read `keela plan`, and add \
                 `--replace {target}` if it is right that this one takes over"
            ));
        }

        let is_silent = |one: &&Installing| one.takes_over() && !wish.replace.contains(&one.target);

        let mut installing = worked.installs.iter().filter_map(Step::installing);

        if let Some(Installing { target, title, .. }) = installing.find(is_silent) {
            return Err(format!(
                "{title} is here already, and Keela did not install it, so nothing was changed. Read `keela plan`, and \
                 add `--replace {target}` if it is right that another version takes its name"
            ));
        }
    }

    if worked.has_change() {
        agree(worked, saved.is_some(), answers, omitted)?;
    }

    let has_programs = worked.installs.iter().any(|step| step.installing().is_some());

    install::put(&mut worked.place, &worked.installs)?;

    write(worked).map_err(|why| {
        if has_programs { format!("the programs are installed, but {why}") } else { why }
    })
}

/// Changes the files, and has their programs take them.
fn write(worked: &mut Worked) -> Result<(), String> {
    worked.note_homes()?;

    install::check_that_none_runs(&worked.place, &worked.installs)?;

    let copies = worked.prepare()?;

    // Also without a change, because the record can have to say something else.
    apply(&worked.place.root, &worked.plan, &mut worked.place.ownership)
        .map_err(|error| error.to_string())?;

    worked.is_done = true;
    worked.have_taken(copies)?;

    install::release(&mut worked.place, &worked.installs)
        .map_err(|why| format!("the files are changed, but Keela {why}"))
}

/// Asks about each edit of somebody else whether it goes. Everything but a clear yes keeps it, also when
/// nobody is here. The whole plan is shown after that, with another question.
fn choose(worked: &mut Worked, wish: &Wish) -> Result<(), String> {
    let mut names = wish.overwrite.clone();
    let mut has_asked = false;

    for (name, Kept { question, shown }) in plan::kept(&worked.plan) {
        let shown = look::listing("Somebody Changed This Since Keela Wrote It", &shown);

        let answer = agree::change(&look::groups([shown]), question);

        has_asked = answer.is_some();

        if answer == Some(true) {
            names.insert(name);
        }
    }

    for (name, setting, title) in worked.kept_in_programs() {
        let shown = format!(
            "Somebody changed `{}` in {title} since Keela set it up.\n",
            printable(&setting)
        );

        if agree::change(&shown, "Overwrite it?") == Some(true) {
            names.insert(name);
        }
    }

    if names == wish.overwrite {
        worked.is_kept = has_asked;

        return Ok(());
    }

    worked.overwrite(names, wish)?;
    worked.is_free()
}

/// Asks about the changes, and once more about what can run. Whoever has a saved plan read it already.
fn agree(
    worked: &mut Worked,
    is_saved: bool,
    answers: &Answers,
    omitted: &[Omission],
) -> Result<(), String> {
    if !answers.yes && !is_saved {
        let shown = look::groups([
            left_out(omitted),
            plan::text(worked),
            look::code(&plan::summary_of(worked)),
        ]);

        let answer = agree::change(&shown, "Make these changes?");

        // Nobody reads all of it once more, whatever the answer was.
        worked.is_shown = answer.is_some();

        match answer {
            Some(true) => {}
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

    agree_to_abilities(worked, answers)?;
    agree_to_programs(worked, answers)
}

/// Asks about what can run because of the setup.
fn agree_to_abilities(worked: &Worked, answers: &Answers) -> Result<(), String> {
    let able = plan::abilities_of(worked);

    if answers.allow || able.names.is_empty() {
        return Ok(());
    }

    // It stands right above the question, unless the plan was not shown or left out some of it.
    let shown = if worked.is_shown && !able.is_long {
        String::new()
    } else {
        look::groups([able.shown, worked.origins()])
    };

    let what = match able.names.as_slice() {
        few @ ([_] | [_, _]) => plan::listed(few),
        all => format!("these {}", count(all.len(), "thing")),
    };

    let question = format!("Let {what} run or connect with your rights?");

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

/// Asks about the programs alone, because an old script should never begin to install something.
fn agree_to_programs(worked: &Worked, answers: &Answers) -> Result<(), String> {
    let programs: Vec<_> = worked.installs.iter().filter_map(Step::installing).collect();

    if answers.install || programs.is_empty() {
        return Ok(());
    }

    let lines = programs
        .iter()
        .map(|one| format!("{} {}, from {}", printable(&one.title), one.version, one.host));

    let lines: Vec<_> = lines.map(Branch::new).collect();

    let shown = look::groups([
        look::listing("Programs From The Internet", &lines),
        "They run with your rights.".to_owned(),
    ]);

    match agree::change(&shown, &format!("Install {}?", count(programs.len(), "program"))) {
        Some(true) => Ok(()),
        Some(false) => Err("nothing was changed, because you did not agree to install".to_owned()),

        None => Err("the setup installs programs, and nobody is here to agree. Nothing was changed. Read `keela \
                     plan`, and add `--install` if it is right"
            .to_owned()),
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
    } else if saved.folders != now.folders {
        "a folder is somewhere else".to_owned()
    } else if saved.source != now.source {
        "the setup is different".to_owned()
    } else if saved.plugins != now.plugins {
        "a plugin is different".to_owned()
    } else if saved.missing != now.missing {
        "a secret has a value now, or has none any more".to_owned()
    } else if let Some(file) = file {
        format!("{} or a secret in it is different", printable(file))
    } else if saved.installs != now.installs {
        "a program to install or to remove is different".to_owned()
    } else if saved.programs != now.programs {
        "a program that takes a file is different".to_owned()
    } else {
        "something is different".to_owned()
    };

    Err(format!("{what} since the plan was made, so nothing was changed. Make the plan again"))
}
