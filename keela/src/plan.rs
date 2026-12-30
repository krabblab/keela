//! Shows what a setup would change where agents read it, and changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use anstyle::{AnsiColor, Style};
use keela_compiler::Setup;

use keela_host::{
    AbilityChange, Absent, Action, Change, Copied, Drift, Elsewhere, Exposed, Exposure, Folders,
    Hidden, Installs, Left, Note, Ownership, Part, Plan, PlanRequest, Strayed, Targets, Values,
    Vaults, Wanted, absent, beside, checksum, count_blanks, home, plan, print_text, printable,
    read_up_to, real, real_path, recover, shells, strayed, working_folder, write_whole,
};

use keela_target::{
    Ability, AbilityKind, Block, Command, Description, Output, Scope, abilities, is_in,
};

use keela_types::{Project, Repository};
use serde::{Deserialize, Serialize};

use crate::generate::{Proposed, Unmade};
use crate::install::{self, SavedInstall, Step};
use crate::look::{self, Branch, DIM};
use crate::report::{Report, count};
use crate::take::{Act, Program, SavedProgram, Want};
use crate::{agree, check, generate, import};

/// The version of a saved plan. An `apply` that reads another one refuses it.
pub const VERSION: u32 = 3;

/// More than any plan has.
pub const MOST_BYTES: u64 = 16_000_000;

/// More things in the way than somebody reads at once. The plan as JSON has all of them.
const MOST_CONFLICTS: usize = 40;

pub const WARN: Style = AnsiColor::Yellow.on_default();

/// What to plan, and where to keep the plan.
#[derive(Clone)]
pub struct Wish {
    pub target: Option<String>,
    pub is_home: bool,
    /// The names of the parts that become as the setup has them, although somebody changed them.
    pub overwrite: BTreeSet<String>,
    /// The targets whose programs get this setup in the place of another one.
    pub replace: BTreeSet<String>,
    /// The version that somebody saw in a plan for each target that wants the newest one.
    pub versions: BTreeMap<String, String>,
    /// Whether no program is asked or given anything.
    pub is_files_only: bool,
    pub output: Option<PathBuf>,
    /// Whether the plan will be done right away, so an interrupted one can be put back first.
    pub is_change: bool,
    /// Whether a difference has an exit code of its own.
    pub is_check: bool,
    /// Whether to show the commands that are left to a person, also when nothing changes.
    pub has_commands: bool,
}

/// A plan with everything that it was made from.
pub struct Worked {
    pub plan: Plan,
    pub place: Placed,
    /// The programs that take a file of it.
    pub programs: Vec<Program>,
    /// The programs that come and go.
    pub installs: Vec<Step>,
    /// The folders that an agent looks for somewhere else.
    pub strayed: Vec<Strayed>,
    /// The programs that are not there, and that only a person installs.
    pub absent: Vec<Absent>,
    given: Given,
    pub saved: Saved,
    /// Where the plan is kept, when somebody asked for that.
    pub file: Option<PathBuf>,
    pub is_done: bool,
    /// Whether somebody saw it already, with a question below.
    pub is_shown: bool,
    /// Whether somebody saw every edit in a question of its own, and keeps it.
    pub is_kept: bool,
    values: Values,
    /// What people call each target.
    titles: BTreeMap<String, String>,
    is_home: bool,
    /// Whether somebody asked for the commands that are left to a person.
    has_commands: bool,
}

/// What the setup says.
struct Given {
    /// The checksum of its source.
    source: String,
    plugins: BTreeMap<String, String>,
    wanted: Vec<Wanted>,
    /// Where the program of a target is, when the setup says so.
    folders: BTreeMap<String, Result<Option<String>, String>>,
    /// The version that a program has to have, when the setup says so.
    versions: BTreeMap<String, String>,
    /// The repositories that a part of it comes from.
    imports: Vec<Repository>,
    /// Whether it goes away, so it says nothing any more.
    is_removal: bool,
}

/// A plan in a file. It is no list of orders: `keela apply` plans again, and goes on only when
/// everything is still the same. So whoever changes the file can stop an apply, and not steer it. The one exception is
/// the number behind `latest`, which can become another release of the same source.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub plan: u32,
    pub keela: String,
    /// The folder of the project or of the person.
    pub root: String,
    /// Its folders that are somewhere else.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: Folders,
    pub setup: String,
    pub target: Option<String>,
    pub home: bool,
    /// The names of the parts that are overwritten although somebody changed them.
    pub overwrite: BTreeSet<String>,
    /// The targets whose programs get this setup in the place of another one.
    pub replace: BTreeSet<String>,
    pub files_only: bool,
    /// The checksum of the setup with every file that it uses.
    pub source: String,
    /// The checksum of each plugin.
    pub plugins: BTreeMap<String, String>,
    /// The checksum of what the plugins propose, in which a secret is only a name.
    pub proposal: String,
    /// The files that will change.
    pub files: BTreeMap<String, SavedFile>,
    /// How the programs were that take a file.
    pub programs: Vec<SavedProgram>,
    /// The programs that come and go.
    pub installs: Vec<SavedInstall>,
    /// The secrets that had no value.
    pub missing: BTreeSet<String>,
    /// The same lines that people see, so that the file can be read, too.
    pub changes: Vec<String>,
}

/// A file by its checksums. They begin with a salt that only this user has, because a file can have a
/// short secret, and somebody else could try them all.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFile {
    /// One that is not there has none.
    pub before: Option<String>,
    pub after: Option<String>,
    pub executable: bool,
}

pub const INTERRUPTED: &str = "an earlier change ended in the middle. `keela apply` and `keela remove` put its files back \
                               before they do anything else";

pub fn run(file: &Path, wish: &Wish) -> Report {
    let mut report = Report::new("plan");

    if let Some(worked) = work_out(file, wish, &mut report) {
        finish(worked, file, wish, &mut report);
    }

    report
}

/// The command that does what a plan shows.
fn next(file: &Path, wish: &Wish) -> String {
    let mut command = format!("keela apply{}", import::file_part(file));

    let mut add = |option: &str, value: Option<&String>| {
        let value = value.map(|value| format!(" {}", shells::word(value))).unwrap_or_default();

        let _ = write!(command, " --{option}{value}");
    };

    if wish.is_home {
        add("home", None);
    }

    if let Some(target) = &wish.target {
        add("target", Some(target));
    }

    wish.overwrite.iter().for_each(|name| add("overwrite", Some(name)));
    wish.replace.iter().for_each(|name| add("replace", Some(name)));

    if wish.is_files_only {
        add("files-only", None);
    }

    printable(&command)
}

fn finish(mut worked: Worked, file: &Path, wish: &Wish, report: &mut Report) {
    report.summary = summary_of(&worked);
    report.differs = wish.is_check && worked.differs();

    if worked.has_change() {
        report.summary.push_str("\nNothing is changed yet");

        // One that is kept in a file says how it goes on below.
        if worked.is_free().is_ok() && worked.plan.missing.is_empty() && wish.output.is_none() {
            let _ = write!(report.summary, ", so do it with `{}`", next(file, wish));
        }

        report.summary.push('.');
    }

    if let Err(why) = worked.is_free() {
        report.stop(why);
    } else if let Some(output) = &wish.output {
        match save(output, &worked.saved) {
            Ok(()) => worked.file = Some(output.clone()),
            Err(why) => report.stop(why),
        }
    }

    if let Some(file) = &worked.file {
        let part = printable(&shells::word(&file.display().to_string()));

        // A plan is not right any more once a secret has a value, so nobody could do this one.
        let next = if !worked.plan.missing.is_empty() {
            "The plan is kept. Make it again when every secret has a value.".to_owned()
        } else if worked.has_change() {
            format!("The plan is kept, so do exactly this with `keela apply --plan {part}`.")
        } else {
            format!("The plan is kept as {part}.")
        };

        report.summary.push('\n');
        report.summary.push_str(&next);
    }

    report.planned = Some(worked);
}

impl Worked {
    /// Why each secret has no value that a password manager should have.
    pub fn unread(&self) -> BTreeMap<String, String> {
        self.values.failures()
    }

    /// The folders that are somewhere else and that this setup has something in, with the real ones.
    pub fn folders(&self) -> impl Iterator<Item = (&str, &str)> {
        let changed = self.plan.changes.iter().map(|change| &change.part);
        let edited = self.plan.drift.iter().map(|drift| &drift.part);
        let mine = self.plan.owned.iter().filter(|owned| owned.source == self.place.source);
        let paths: Vec<_> = changed.chain(edited).chain(mine.map(|owned| &owned.part)).collect();

        self.place.ownership.elsewhere().iter().filter_map(move |(usual, real)| {
            let is_used = paths.iter().any(|part| is_in(part.path(), usual));

            is_used.then_some((&**usual, &**real))
        })
    }

    /// The repositories that a part of the setup comes from.
    pub fn imports(&self) -> &[Repository] {
        &self.given.imports
    }

    /// The same for people, in lines of their own.
    pub fn origins(&self) -> String {
        let imports = self.imports().iter().map(|import| Branch::new(import::origin(import)));

        look::listing("Imported Code", &imports.collect::<Vec<_>>())
    }

    /// What people call a target.
    pub fn title(&self, target: &str) -> String {
        printable(self.titles.get(target).map_or(target, String::as_str))
    }

    /// Gives each program the title by which this plan calls its target.
    fn name_programs(&mut self) {
        let titles = &self.titles;
        let steps = self.installs.iter_mut().filter_map(Step::title_mut);
        let programs = self.programs.iter_mut().map(|one| (&*one.target, &mut one.title));

        for (target, title) in steps.chain(programs) {
            if let Some(known) = titles.get(target) {
                title.clone_from(known);
            }
        }
    }

    fn has_file_change(&self) -> bool {
        !self.plan.changes.is_empty() || !self.plan.abilities.is_empty()
    }

    pub fn has_change(&self) -> bool {
        self.has_file_change()
            || self.programs.iter().any(Program::is_act)
            || self.installs.iter().any(Step::is_change)
    }

    /// The commands that Keela leaves to a person, because it does not run them itself.
    pub fn left(&self) -> impl Iterator<Item = &Left> {
        self.plan.commands.iter().filter(|left| {
            left.is_undo
                || self
                    .programs
                    .iter()
                    .all(|program| program.target != left.target || program.is_left())
        })
    }

    /// The commands that are left to a person, with the target of each, and whether they are due now.
    pub fn commands(&self) -> impl Iterator<Item = (&Left, bool)> {
        self.left().map(|left| {
            let is_due =
                left.is_undo || (self.is_touched(&left.target) && !self.is_held(&left.target));

            let is_due = is_due && left.command.is_some();

            (left, is_due)
        })
    }

    /// The files of a target that others can write into, too. A command takes them as they are.
    pub fn shared(&self, target: &str) -> BTreeSet<&str> {
        self.outputs_of(target)
            .filter(|output| !matches!(output, Output::File { .. }))
            .map(Output::path)
            .collect()
    }

    fn outputs_of(&self, target: &str) -> impl Iterator<Item = &Output> {
        self.given
            .wanted
            .iter()
            .filter(move |one| one.target == target)
            .flat_map(|one| &one.outputs)
    }

    /// The first file of a target with something of another setup that is not as Keela wrote it.
    fn elsewhere(&self, target: &str) -> Option<&Elsewhere> {
        self.plan
            .elsewhere
            .iter()
            .find(|other| self.outputs_of(target).any(|output| output.path() == other.path))
    }

    /// Whether anything changes for a target. A file that it shares can be on the account of another one.
    fn is_touched(&self, target: &str) -> bool {
        self.plan.changes.iter().any(|change| self.is_about(target, &change.target, &change.part))
    }

    /// Whether what a target gets is not what its setup says, so that a command would work with something
    /// else.
    fn is_held(&self, target: &str) -> bool {
        !self.plan.conflicts.is_empty()
            || !self.plan.missing.is_empty()
            // Nobody can say whose items these are.
            || self.plan.edited_items > 0
            || self.plan.kept().any(|drift| self.is_about(target, &drift.target, &drift.part))
            || self.elsewhere(target).is_some()
    }

    fn is_about(&self, target: &str, of: &str, part: &Part) -> bool {
        of == target || self.outputs_of(target).any(|output| output.path() == part.path())
    }

    /// Whether what is there is not what the setup says.
    pub fn differs(&self) -> bool {
        self.plan.differs(self.is_done)
            || self.programs.iter().any(Program::differs)
            || self
                .installs
                .iter()
                .any(|step| step.is_behind() || (!self.is_done && step.is_change()))
    }

    /// Plans again with another answer to what becomes of the edits.
    pub fn overwrite(&mut self, names: BTreeSet<String>, wish: &Wish) -> Result<(), String> {
        let wish = Wish { overwrite: names, ..wish.clone() };

        (self.plan, self.saved) = compare(&self.place, &self.given, &wish, &self.values)?;

        self.decide();
        self.save_installs();

        Ok(())
    }

    /// Whether nothing is in the way, and everything that somebody wants to overwrite is there.
    pub fn is_free(&self) -> Result<(), String> {
        let is_known = |name: &&String| {
            let mut drift = self.plan.drift.iter();

            let mut edits = self.programs.iter().flat_map(|program| &program.edits);

            drift.any(|drift| drift.part.name() == **name) || edits.any(|edit| edit.name == **name)
        };

        for program in &self.programs {
            if let Act::Stop(why) = &program.act {
                return Err(format!(
                    "{}, so nothing can be changed yet",
                    why.trim_end_matches('.')
                ));
            }
        }

        for program in self.programs.iter().filter(|program| program.is_left()) {
            if let Some(edit) = program.edits.iter().find(|edit| edit.is_overwritten) {
                return Err(format!(
                    "{} takes nothing from Keela now, so `{}` cannot be overwritten. `keela plan` says why",
                    program.title, edit.name
                ));
            }
        }

        let unknown = self.saved.overwrite.iter().find(|name| !is_known(name));

        if let Some(name) = unknown.filter(|_| self.plan.conflicts.is_empty()) {
            return Err(format!(
                "nobody changed `{}` since Keela wrote it, so there is nothing to overwrite. `keela plan` \
                 shows the names",
                printable(name)
            ));
        }

        match self.plan.conflicts.len() {
            0 => Ok(()),

            found => {
                Err(format!("{} in the way, so this cannot be applied yet", count(found, "thing")))
            }
        }
    }
}

impl Worked {
    /// Looks at the programs that take a file of this setup.
    fn look_for_programs(&mut self, targets: &[Description], wish: &Wish) {
        if wish.is_files_only {
            return;
        }

        let strange = strange_folders(&self.place);

        for target in targets {
            let Some(takes) = &target.takes else { continue };

            if self.outputs_of(&target.name).any(|output| output.path() == takes.file) {
                let text = self.text_for(&target.name, &takes.file);
                let beside = self.beside(&target.name, &takes.file, text.as_deref());
                let folder = self.given.folders.get(&target.name).cloned().unwrap_or(Ok(None));

                let installing = self
                    .installs
                    .iter()
                    .filter_map(Step::installing)
                    .find(|installing| installing.target == target.name);

                let want = self.want(text.as_deref(), &beside);
                let found = Program::find(target, folder, &strange, want, installing);

                self.programs.extend(found);
            }
        }

        self.count_as_new();
        self.save_programs();
    }

    /// Whatever a program takes is new to it until it had that from Keela, also when the file was there already.
    fn count_as_new(&mut self) {
        for program in &self.programs {
            let able = self.given.wanted.iter().filter(|one| one.target == program.target);

            for ability in able.flat_map(|one| &one.abilities) {
                let is_shown = self.plan.abilities.iter().any(|change| {
                    change.action != Action::Remove
                        && change.target == program.target
                        && change.ability == *ability
                });

                if !is_shown && program.is_new(ability) {
                    self.plan.abilities.push(AbilityChange {
                        action: Action::Add,
                        target: program.target.clone(),
                        ability: ability.clone(),
                        before: None,
                        is_unsure: false,
                    });
                }
            }
        }

        // Somebody who reads a saved plan sees the same.
        self.saved.changes = saved_lines(&self.plan, &self.given.imports);
    }

    fn abilities_for(&self, target: &str) -> impl Iterator<Item = &Ability> {
        let wanted = self.given.wanted.iter().filter(move |one| one.target == target);

        wanted.flat_map(|one| &one.abilities)
    }

    /// What is in a file that no part of the setup has.
    fn beside(&self, target: &str, file: &str, text: Option<&str>) -> Vec<String> {
        let outputs: Vec<_> =
            self.outputs_of(target).filter(|output| output.path() == file).collect();

        text.map(|text| beside(text, &self.place.section, &outputs).unwrap_or_else(|why| vec![why]))
            .unwrap_or_default()
    }

    /// What a program gets, or nothing as long as that is not what the setup says.
    pub fn text_for(&self, target: &str, file: &str) -> Option<String> {
        if self.is_held(target) {
            return None;
        }

        match self.plan.files.iter().find(|change| change.path == file) {
            Some(change) => change.after.clone(),

            None => read_up_to(&self.place.path_of(file), MOST_BYTES)
                .ok()
                .flatten()
                .and_then(|text| String::from_utf8(text).ok()),
        }
    }

    fn want<'w>(&'w self, text: Option<&'w str>, beside: &'w [String]) -> Want<'w> {
        Want { source: &self.place.source, text, beside, overwrite: &self.saved.overwrite }
    }

    /// Decides again what the programs do, without asking them.
    fn decide(&mut self) {
        let mut programs = std::mem::take(&mut self.programs);

        for program in &mut programs {
            let text = self.text_for(&program.target, &program.file);

            let beside = self.beside(&program.target, &program.file, text.as_deref());

            program.decide(self.want(text.as_deref(), &beside));
        }

        self.programs = programs;
        self.count_as_new();
        self.save_programs();
    }

    /// The edits in programs that stay for now: the name to overwrite each, the setting, and the program.
    pub fn kept_in_programs(&self) -> Vec<(String, String, String)> {
        let edits =
            self.programs.iter().flat_map(|one| one.edits.iter().map(move |edit| (one, edit)));

        edits
            .filter(|(_, edit)| !edit.is_overwritten)
            .map(|(one, edit)| (edit.name.clone(), edit.setting.clone(), one.title.clone()))
            .collect()
    }

    /// Whether the setup says something about the program of a target.
    pub fn is_about_program(&self, target: &str) -> bool {
        self.programs.iter().any(|program| program.target == target)
            || self.given.versions.contains_key(target)
    }

    fn save_installs(&mut self) {
        self.saved.changes.extend(self.installs.iter().filter_map(Step::line));

        self.saved.installs = self.installs.iter().filter_map(Step::saved).collect();
    }

    fn save_programs(&mut self) {
        let lines = self.programs.iter().flat_map(|program| {
            program
                .lines(&self.place, self.is_home)
                .into_iter()
                .map(|line| format!("{}: {line}", program.title))
        });

        self.saved.changes.extend(lines);
        self.saved.programs = self.programs.iter().map(Program::saved).collect();
    }

    /// Remembers where the programs of Keela have their settings, so that it finds each one that runs.
    pub fn note_homes(&mut self) -> Result<(), String> {
        let Some(installs) = &mut self.place.installs else { return Ok(()) };

        for program in &self.programs {
            if let Some(home) = program.folder() {
                installs.lives_in(&program.target, home)?;
            }
        }

        Ok(())
    }

    /// Looks at the programs once more, and keeps copies of what they have.
    pub fn prepare(&mut self) -> Result<Vec<Option<Copied>>, String> {
        let mut programs = std::mem::take(&mut self.programs);

        let copies = programs
            .iter_mut()
            .map(|program| {
                let text = self.text_for(&program.target, &program.file);

                let beside = self.beside(&program.target, &program.file, text.as_deref());

                program.prepare(self.want(text.as_deref(), &beside))
            })
            .collect();

        self.programs = programs;

        copies
    }

    /// Has the programs take the files that were just written. The first that fails ends it, and the next
    /// `keela apply` goes on from there.
    pub fn have_taken(&mut self, copies: Vec<Option<Copied>>) -> Result<(), String> {
        let mut programs = std::mem::take(&mut self.programs);

        let done =
            programs.iter_mut().zip(copies).filter(|(program, _)| program.is_act()).try_for_each(
                |(program, copies)| {
                    let text = self
                        .text_for(&program.target, &program.file)
                        .ok_or_else(|| format!("{} is not there any more", program.file))?;

                    let able: Vec<_> = self.abilities_for(&program.target).cloned().collect();

                    program.finish(copies, &self.place, &text, &able)
                },
            );

        self.programs = programs;

        done.map_err(|why| {
            format!("the files are written, but {why}. `keela apply` goes on from here")
        })
    }
}

/// Works out a plan, or says in the report why there is none.
pub fn work_out(file: &Path, wish: &Wish, report: &mut Report) -> Option<Worked> {
    // First, because an earlier change can be put back although the setup has mistakes.
    let place = place_of(file, wish, report);

    let project = check::open(file, report)?;
    let checked = check::looked_at(file, &project, report)?;
    let chosen = check::chosen(wish.target.as_deref(), &project, report).ok()?;
    let (setup, omitted) = check::setup_of(file, &project, &checked, chosen, report)?;

    report.omitted = omitted;

    let worked = place.map_err(Unmade::from).and_then(|place| {
        let scope = if wish.is_home { Scope::Home } else { Scope::Project };

        let targets = targets_of(file, &place, &project, &setup, chosen)?;
        let mut wanted = Vec::new();
        let mut plugins = BTreeMap::new();
        let mut folders = BTreeMap::new();
        let mut versions = BTreeMap::new();
        let mut astray = Vec::new();

        let absent = targets.iter().filter_map(|target| absent(target)).collect();
        let proposals = generate::proposals(&setup, &targets, scope, chosen.is_some())?;

        for Proposed { target, blocks, proposal, sha256 } in proposals {
            if let Some(version) = target.version_for(&blocks)? {
                versions.insert(target.name.clone(), version.to_owned());
            }

            if wish.is_home {
                let elsewhere = place.ownership.elsewhere();
                let value_of = |name: &str| std::env::var_os(name);

                astray.extend(strayed(&place.root, elsewhere, target, &proposal.outputs, value_of));
            }

            plugins.insert(target.name.clone(), sha256);
            folders.insert(target.name.clone(), target.folder_in(&blocks));

            wanted.push(Wanted {
                target: target.name.clone(),
                outputs: proposal.outputs,
                abilities: abilities(&blocks, target),
                hiding: target.hiding.iter().filter(|one| one.scope == scope).cloned().collect(),
                locks: target.locks_in(scope),
                commands: proposal.commands,
                secrets: blocks.iter().flat_map(Block::secrets).collect(),
            });
        }

        let imports = project.repositories().cloned().collect();

        let mut worked = worked_out(
            place,
            Given {
                source: sum_of(&project),
                plugins,
                wanted,
                folders,
                versions,
                imports,
                is_removal: false,
            },
            wish,
        )?;

        worked.strayed = astray;
        worked.absent = absent;
        worked.installs = install::work_out(&worked.place, &targets, &worked.given.versions, wish)?;

        // One of them can come with this plan.
        worked.look_for_programs(project.targets(), wish);
        worked.name_programs();
        worked.save_installs();

        Ok(worked)
    });

    worked.map_err(|why| why.tell(file, &project, report)).ok()
}

/// Works out how a setup goes away. Its file is not read, so it can be broken or gone.
pub fn work_out_removal(file: &Path, wish: &Wish, report: &mut Report) -> Result<Worked, String> {
    let place = place_of(file, wish, report)?;

    if place.is_here(wish.target.as_deref()) {
        let given = Given {
            source: String::new(),
            plugins: BTreeMap::new(),
            wanted: Vec::new(),
            folders: BTreeMap::new(),
            versions: BTreeMap::new(),
            imports: Vec::new(),
            is_removal: true,
        };

        let mut worked = worked_out(place, given, wish)?;

        worked.installs = install::gone(&worked.place, &[], wish)?;
        worked.save_installs();

        return Ok(worked);
    }

    let shown = printable(&file.display().to_string());
    let others: BTreeSet<_> = place.ownership.owned().iter().map(|owned| &owned.source).collect();
    let others: Vec<_> = others.into_iter().map(|source| printable(source)).collect();

    Err(if others.is_empty() {
        format!("nothing of {shown} is here, and nothing of another setup")
    } else {
        format!("nothing of {shown} is here. Keela has parts of {}", others.join(", "))
    })
}

/// Where a setup goes, with what Keela knows about that place.
pub struct Placed {
    pub root: PathBuf,
    /// The whole path of the setup without a link, by which the record knows it.
    pub source: String,
    /// The path as somebody gave it, but from the root of the disk.
    setup: String,
    section: String,
    /// Nobody else can change anything as long as this is here.
    pub ownership: Ownership,
    /// The same for the programs of a person. A folder of a project has none.
    pub installs: Option<Installs>,
}

impl Placed {
    fn is_here(&self, target: Option<&str>) -> bool {
        let is_of = |one: &str| target.is_none_or(|target| target == one);
        let mut owned = self.ownership.owned().iter();

        owned.any(|owned| {
            let mut targets = owned.shared_with.iter().chain([&owned.target]);

            owned.source == self.source && targets.any(|target| is_of(target))
        }) || self
            .installs
            .iter()
            .flat_map(|installs| installs.of(&self.source))
            .any(|(target, _)| is_of(target))
    }

    /// Where one of its files really is.
    pub fn path_of(&self, file: &str) -> PathBuf {
        real_path(&self.root, self.ownership.elsewhere(), file)
    }

    /// How somebody finds a file or a folder of it from here.
    fn name_of(&self, path: &str) -> String {
        let real = self.path_of(path);

        if real == self.root.join(path) { path.to_owned() } else { real.display().to_string() }
    }
}

fn place_of(file: &Path, wish: &Wish, report: &mut Report) -> Result<Placed, String> {
    let shown = printable(&file.display().to_string());

    let root = if wish.is_home {
        home().ok_or("nothing says where your home folder is. Set `HOME`")?
    } else {
        working_folder().map_err(|error| format!("cannot use this folder: {error}"))?
    };

    // The record knows a setup by its file, whichever way leads to it, also when it is gone.
    let whole = std::path::absolute(file);
    let real = whole.as_ref().ok().and_then(|whole| real(whole).ok());

    let (Ok(whole), Some(real)) = (whole, real) else {
        return Err(format!(
            "cannot say where {shown} is. If it is a link to a file that is gone, name that file"
        ));
    };

    let text = |path: &Path| {
        let text = path.to_str().map(str::to_owned);

        text.ok_or_else(|| format!("{shown} has a path that is no text"))
    };

    let section = file.file_stem().and_then(|stem| stem.to_str());
    let section = section.ok_or_else(|| format!("{shown} has a name that is no text"))?;

    let mut ownership = Ownership::open(&root).map_err(|error| error.to_string())?;

    if wish.is_change {
        report.recovered = recover(&root, &mut ownership).map_err(|error| error.to_string())?;
    } else if ownership.is_interrupted() {
        return Err(INTERRUPTED.to_owned());
    }

    Ok(Placed {
        source: text(&real)?,
        setup: text(&whole)?,
        section: section.to_owned(),
        ownership,
        installs: wish.is_home.then(Installs::open).transpose()?,
        root,
    })
}

fn targets_of<'p>(
    file: &Path,
    place: &Placed,
    project: &'p Project,
    setup: &Setup,
    chosen: Option<&'p Description>,
) -> Result<Vec<&'p Description>, String> {
    let shown = printable(&file.display().to_string());

    let targets = match chosen {
        Some(chosen) => vec![chosen],
        None => generate::named(setup, project.targets()),
    };

    // One that is there already can also go away, when the source has nothing any more.
    if place.is_here(None) {
        return Ok(targets);
    }

    if setup.blocks.is_empty() {
        return Err(format!("{shown} offers no part of a setup. Write `pub` before an agent"));
    }

    if targets.is_empty() {
        return Err(format!(
            "nothing in {shown} says which target it is for. Write `targets = [...]`, or choose one \
             with `--target`"
        ));
    }

    Ok(targets)
}

/// The titles of all installed targets, because a plan can also be about one that the setup does not name any more.
/// A title that two of them have comes with the name, so nobody takes one for the other.
fn titles() -> BTreeMap<String, String> {
    let installed = Targets::open().and_then(|targets| targets.list()).unwrap_or_default();
    let all: Vec<_> = installed.into_iter().map(|one| one.description).collect();

    let title = |one: &Description| {
        // Upper and lower case look too much alike to tell two targets apart.
        let is_same = |other: &&Description| other.title.to_lowercase() == one.title.to_lowercase();

        if all.iter().filter(is_same).count() > 1 {
            format!("{} (`{}`)", one.title, one.name)
        } else {
            one.title.clone()
        }
    };

    all.iter().map(|one| (one.name.clone(), title(one))).collect()
}

fn worked_out(place: Placed, given: Given, wish: &Wish) -> Result<Worked, String> {
    let values = Values::of(Vaults::open());
    let (plan, saved) = compare(&place, &given, wish, &values)?;

    Ok(Worked {
        plan,
        place,
        programs: Vec::new(),
        installs: Vec::new(),
        strayed: Vec::new(),
        absent: Vec::new(),
        given,
        saved,
        file: None,
        is_done: false,
        is_shown: false,
        is_kept: false,
        values,
        titles: titles(),
        is_home: wish.is_home,
        has_commands: wish.has_commands,
    })
}

fn compare(
    place: &Placed,
    given: &Given,
    wish: &Wish,
    values: &Values,
) -> Result<(Plan, Saved), String> {
    let Placed { root, source, setup, section, ownership, .. } = place;

    let Given { source: sum, plugins, wanted, imports, .. } = given;

    let request = PlanRequest {
        root,
        is_home: wish.is_home,
        source,
        section,
        wanted,
        only: wish.target.as_deref(),
        overwrite: &wish.overwrite,
        is_unread: &|name| values.is_unread(name),
        is_end: given.is_removal,
    };

    let plan = plan(&request, ownership, |name| values.get(name))
        .map_err(|error| format!("cannot open {}: {error}", root.display()))?;

    let proposal = wanted.iter().map(|one| (&one.outputs, &one.commands)).collect::<Vec<_>>();
    let proposal = serde_json::to_vec(&proposal).map_err(|error| error.to_string())?;

    let files = plan.files.iter().map(|file| {
        let print =
            |text: &Option<String>| text.as_ref().map(|text| print_text(text, ownership.salt()));

        let saved = SavedFile {
            before: print(&file.before),
            after: print(&file.after),
            executable: file.is_executable,
        };

        (file.path.clone(), saved)
    });

    let saved = Saved {
        plan: VERSION,
        keela: env!("CARGO_PKG_VERSION").to_owned(),
        root: root.display().to_string(),
        folders: ownership.elsewhere().clone(),
        setup: setup.clone(),
        target: wish.target.clone(),
        home: wish.is_home,
        overwrite: wish.overwrite.clone(),
        replace: wish.replace.clone(),
        files_only: wish.is_files_only,
        source: sum.clone(),
        plugins: plugins.clone(),
        proposal: checksum(&proposal),
        files: files.collect(),
        // Nobody has looked at them yet.
        programs: Vec::new(),
        installs: Vec::new(),
        changes: saved_lines(&plan, imports),
        missing: plan.missing.clone(),
    };

    Ok((plan, saved))
}

/// What people read about a plan, without the programs.
fn saved_lines(plan: &Plan, imports: &[Repository]) -> Vec<String> {
    let from = imports.iter().map(|import| format!("uses {}", import::origin(import)));
    let changes = change_lines(plan).chain(ability_lines(plan)).chain(drift_lines(plan));

    from.chain(changes.map(|line| line.plain())).collect()
}

/// The folders that came with a setup: the one that it is for, the one that it is in, and all repositories around them.
/// The home of the user is none, because that has the user's own programs.
pub fn strange_folders(place: &Placed) -> Vec<PathBuf> {
    let source = Path::new(&place.source).parent();
    let home = home().and_then(|home| home.canonicalize().ok());
    let mut found = BTreeSet::new();

    for folder in [Some(&*place.root), source].into_iter().flatten() {
        let Ok(folder) = folder.canonicalize() else { continue };

        // One can be in another one, as a submodule is.
        let repositories = folder.ancestors().filter(|folder| folder.join(".git").exists());

        found.extend(repositories.map(Path::to_owned));
        found.insert(folder);
    }

    found.retain(|folder| home.as_ref().is_none_or(|home| !home.starts_with(folder)));
    found.into_iter().collect()
}

/// The checksum of every file of a project, with their names.
fn sum_of(project: &Project) -> String {
    let sources = (0..project.files()).filter_map(|file| project.source(file));

    let sums =
        sources.map(|source| format!("{} {}\n", checksum(source.text().as_bytes()), source.name()));

    checksum(sums.collect::<String>().as_bytes())
}

/// Writes a plan, and takes the place of nothing but another one.
fn save(output: &Path, saved: &Saved) -> Result<(), String> {
    let shown = printable(&output.display().to_string());

    let is_free = match output.symlink_metadata() {
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,

        Ok(found) => {
            found.is_file()
                && read_up_to(output, MOST_BYTES)
                    .ok()
                    .flatten()
                    .is_some_and(|text| serde_json::from_slice::<Saved>(&text).is_ok())
        }
    };

    if !is_free {
        return Err(format!("{shown} is there already, and is no plan. Choose another name"));
    }

    let mut text = serde_json::to_vec_pretty(saved).map_err(|error| error.to_string())?;

    text.push(b'\n');

    write_whole(output, &text, false).map_err(|error| format!("cannot write {shown}: {error}"))
}

/// One thing that changes.
pub struct Line {
    /// An edit of somebody else has none.
    action: Option<Action>,
    target: String,
    /// What it is, and for an ability its name.
    what: String,
    /// What an ability does.
    does: Option<String>,
    /// Whether that is a value or a choice, and nothing that something does.
    is_value: bool,
    /// What else there is to say, each to be read behind a comma.
    notes: Vec<String>,
}

impl Line {
    /// All of it in a row, for a plan in a file.
    fn plain(&self) -> String {
        let does = self.does.as_ref().map(|does| format!(": {does}")).unwrap_or_default();
        let notes: String = self.notes.iter().map(|note| format!(", {note}")).collect();

        // In a terminal, the end of the plan says so for all of them.
        let stays = if self.action.is_none() && notes.is_empty() { ", and stays" } else { "" };

        format!("{} {}{does}  for {}{notes}{stays}", self.word(), self.what, self.target)
    }

    /// The mark and the word say the same as the color.
    fn marked(&self, what: &str) -> String {
        let (mark, style) =
            self.action.map_or_else(|| ('!', AnsiColor::Magenta.on_default()), mark);

        format!("{style}{mark} {}{style:#} {what}", self.word())
    }

    /// A part, whose file can stand above it already.
    fn part(&self, what: &str) -> String {
        let notes: String = self.notes.iter().map(|note| format!(", {note}")).collect();
        let notes = brief(&notes, MOST_LETTERS);

        self.marked(&format!("{}{DIM}{notes}{DIM:#}", brief(what, MOST_LETTERS)))
    }

    /// An ability, with what it does below it.
    fn ability(&self, title: &str, most: usize) -> Branch {
        // A value needs no line of its own.
        let (value, does) =
            if self.is_value { (self.does.as_deref(), None) } else { (None, self.does.as_deref()) };

        let value = value.map(|value| format!(": {}", brief(value, most))).unwrap_or_default();
        let does = does.map(agree::sentence);
        let notes = self.notes.iter().map(|note| agree::sentence(note));

        Branch::with(
            self.marked(&format!("{} for {title}{value}", brief(&self.what, most))),
            does.into_iter().chain(notes).map(|line| brief(&line, most)),
        )
    }

    /// Whether somebody who agrees to it has to see more than a plan shows.
    fn is_long(&self) -> bool {
        let texts = self.notes.iter().chain(&self.does).chain([&self.what]);

        texts.into_iter().any(|text| brief(text, MOST_LETTERS) != *text)
    }

    fn word(&self) -> &'static str {
        self.action.map_or("drift", word)
    }
}

/// The mark and the color of a change.
pub fn mark(action: Action) -> (char, Style) {
    let (mark, color) = match action {
        Action::Add => ('+', AnsiColor::Green),
        Action::Change => ('~', AnsiColor::Yellow),
        Action::Remove => ('-', AnsiColor::Red),
    };

    (mark, color.on_default())
}

/// The most letters of a part that a plan shows.
const MOST_LETTERS: usize = 400;

/// A text that cannot push the others away: it says how many blanks are in a row, and how much of it is
/// left out. The plan as JSON has all of it.
fn brief(text: &str, most: usize) -> String {
    const MOST_BLANKS: usize = 2;
    const END: usize = 100;

    let short = count_blanks(text, MOST_BLANKS);
    let letters: Vec<char> = short.chars().collect();

    if letters.len() <= most {
        return short;
    }

    let start: String = letters[..most - END].iter().collect();
    let end: String = letters[letters.len() - END..].iter().collect();

    format!("{start} [{} more letters, see `--json`] {end}", letters.len() - most)
}

pub fn word(action: Action) -> &'static str {
    match action {
        Action::Add => "add",
        Action::Change => "change",
        Action::Remove => "remove",
    }
}

/// What changes in the files.
fn change_lines(plan: &Plan) -> impl Iterator<Item = Line> {
    plan.changes.iter().map(|change| {
        let Change { action, target, part, secrets, was_deleted } = change;
        let secrets: Vec<_> = secrets.iter().map(|name| format!("`{}`", printable(name))).collect();
        let gets = (!secrets.is_empty()).then(|| format!("gets {}", secrets.join(" and ")));
        let again = was_deleted.then(|| "because somebody deleted it".to_owned());

        Line {
            action: Some(*action),
            target: target.clone(),
            what: place(part),
            does: None,
            is_value: false,
            notes: gets.into_iter().chain(again).collect(),
        }
    })
}

/// What can happen because of a change.
fn ability_lines(plan: &Plan) -> impl Iterator<Item = Line> {
    plan.abilities.iter().map(|change| {
        let AbilityChange { action, target, ability, before, is_unsure } = change;
        let before = before.as_ref().map(|before| format!("before: {}", printable(before)));

        let doubt = match (is_unsure, action) {
            (false, _) => None,
            (true, Action::Add) => Some("and can be there already"),
            (true, _) => Some("but an edit that stays can still do what it did"),
        };

        Line {
            action: Some(*action),
            target: target.clone(),
            what: printable(&format!("{} `{}`", ability.kind.text(), ability.name)),
            does: Some(printable(&ability.does)),
            is_value: matches!(ability.kind, AbilityKind::Option | AbilityKind::Permission),
            notes: before.into_iter().chain(doubt.map(str::to_owned)).collect(),
        }
    })
}

/// What somebody changed since Keela wrote it. The edits themselves are not in here, because a saved plan
/// has nothing from the files.
fn drift_lines(plan: &Plan) -> impl Iterator<Item = Line> {
    let line = |Drift { target, part, is_overwritten, .. }: &Drift| Line {
        action: None,
        target: target.clone(),
        what: place(part),
        does: None,
        is_value: false,
        notes: is_overwritten.then(|| "and is overwritten".to_owned()).into_iter().collect(),
    };

    plan.drift.iter().map(line)
}

/// An edit with the lines that differ.
fn drifted(line: &Line, what: &str, drift: &Drift) -> Branch {
    const RED: Style = AnsiColor::Red.on_default();
    const GREEN: Style = AnsiColor::Green.on_default();

    let diff = &drift.diff;

    let differs = diff.lines.iter().map(|line| {
        let (sign, style) = if line.is_new { ('+', GREEN) } else { ('-', RED) };

        format!("{style}{sign} {}{style:#}", line.text)
    });

    let more = (diff.more > 0).then(|| {
        let what = if diff.lines.is_empty() { "line" } else { "more line" };

        format!("{} not shown", count(diff.more, what))
    });

    Branch::with(line.part(what), differs.chain(more))
}

/// A part with what happens to it, and the edit of somebody that is in it.
type Changed<'p> = (Line, &'p Part, Option<&'p Drift>);

/// What changes in the files of each target, and what somebody changed there. The parts of one file stand below
/// it. A file itself has no mark then, because it can have more than what Keela puts there.
fn trees(worked: &Worked) -> Vec<String> {
    let plan = &worked.plan;

    // Items of a list share their part. When there are more of them than edits, nobody can say which is which,
    // and each edit stands alone.
    let is_same = |change: &Change, drift: &Drift| {
        drift.is_overwritten
            && (drift.action, &drift.part, &drift.target)
                == (change.action, &change.part, &change.target)
    };

    let is_clear = |change: &Change| {
        let edits = plan.drift.iter().filter(|drift| is_same(change, drift)).count();

        let alike = |other: &&Change| {
            (other.action, &other.part, &other.target)
                == (change.action, &change.part, &change.target)
        };

        plan.changes.iter().filter(alike).count() == edits
    };

    // Each change takes its edit away from here.
    let mut edits: Vec<_> = drift_lines(plan).zip(&plan.drift).collect();

    // A change that goes over an edit is one thing for whoever reads it, and not two.
    let mut edit_below = |change: &Change| {
        let found = edits.iter().position(|(_, drift)| is_same(change, drift));

        found.filter(|_| is_clear(change)).map(|at| edits.remove(at).1)
    };

    let changes = change_lines(plan).zip(&plan.changes).map(|(mut line, change)| {
        let drift = edit_below(change);

        line.notes.extend(drift.map(|_| "over what somebody changed there".to_owned()));

        (line, &change.part, drift)
    });

    let changes: Vec<Changed> = changes.collect();

    // Whoever just kept an edit has seen it.
    if worked.is_kept {
        edits.clear();
    }

    let edits = edits.into_iter().map(|(line, drift)| (line, &drift.part, Some(drift)));

    let mut targets: BTreeMap<String, BTreeMap<&str, Vec<Changed>>> = BTreeMap::new();

    for (line, part, drift) in changes.into_iter().chain(edits) {
        let files = targets.entry(worked.title(&line.target)).or_default();

        files.entry(part.path()).or_default().push((line, part, drift));
    }

    let branch = |line: &Line, what: &str, drift: Option<&Drift>| match drift {
        Some(drift) => drifted(line, what, drift),
        None => Branch::new(line.part(what)),
    };

    let tree = |(title, files): (String, BTreeMap<&str, Vec<Changed>>)| {
        let files = files.into_iter().map(|(path, parts)| match parts.as_slice() {
            [(line, part, drift)] => branch(line, &place(part), *drift),

            parts => Branch {
                label: printable(path),
                inside: parts
                    .iter()
                    .map(|(line, part, drift)| {
                        let whole = || "the whole file".to_owned();

                        branch(line, &inside(part).unwrap_or_else(whole), *drift)
                    })
                    .collect(),
            },
        });

        look::listing(&title, &files.collect::<Vec<_>>())
    };

    targets.into_iter().map(tree).collect()
}

/// What somebody can do about each edit that stays, unless they just said that it does.
pub fn advice_of(worked: &Worked) -> String {
    if worked.is_shown || worked.is_kept {
        return String::new();
    }

    let edits = worked.plan.drift.iter().filter(|drift| !drift.is_overwritten);
    let mut lines: Vec<String> = Vec::new();

    // Parts that share a name share the advice, too.
    for line in edits.filter_map(|drift| advice(drift, worked.given.is_removal, worked.is_done)) {
        if !lines.contains(&line) {
            lines.push(line);
        }
    }

    lines.join("\n")
}

/// What somebody can do about an edit that stays.
fn advice(drift: &Drift, is_removal: bool, is_done: bool) -> Option<String> {
    let what = match drift.action {
        // Keela knows nothing about it any more, and the summary says that it is theirs.
        Action::Remove if is_removal && is_done => return None,

        Action::Add => {
            "One item is changed or gone. Move the edit into the setup, or add it again with"
        }

        Action::Change => "Move the edit into the setup, or overwrite it with",
        Action::Remove if is_removal => "It is yours then. Remove it with",

        Action::Remove => {
            "The setup has it no more. Put it back in there with the edit, or remove it with"
        }
    };

    Some(format!("{what} `--overwrite {}`.", shells::word(&drift.part.name())))
}

/// An edit that stays, unless somebody chooses otherwise.
pub struct Kept {
    pub question: &'static str,
    /// What people see before they answer.
    pub shown: Vec<Branch>,
}

/// The edits that stay for now, by their names. Parts that share a name are one.
pub fn kept(plan: &Plan) -> BTreeMap<String, Kept> {
    let mut kept = BTreeMap::new();
    let edits = drift_lines(plan).zip(&plan.drift).filter(|(_, drift)| !drift.is_overwritten);

    for (line, drift) in edits {
        let question = match drift.action {
            Action::Add => "It is changed or gone. Add it again?",
            Action::Change => "Overwrite it?",
            Action::Remove => "Remove it anyway?",
        };

        let one =
            kept.entry(drift.part.name()).or_insert_with(|| Kept { question, shown: Vec::new() });

        one.shown.push(drifted(&line, &line.what, drift));
    }

    kept
}

/// What a setup lets run from now on, for a question.
pub struct Able {
    /// All of it in full, because somebody agrees to it.
    pub shown: String,
    pub names: Vec<String>,
    /// Whether a plan leaves out some of the text.
    pub is_long: bool,
}

pub fn abilities_of(worked: &Worked) -> Able {
    let lines: Vec<_> =
        ability_lines(&worked.plan).filter(|line| line.action != Some(Action::Remove)).collect();

    let branches: Vec<_> =
        lines.iter().map(|line| line.ability(&worked.title(&line.target), usize::MAX)).collect();

    Able {
        shown: look::listing(ABLE, &branches),
        names: named(worked, &lines),
        is_long: lines.iter().any(Line::is_long),
    }
}

/// What can run, by its name. Two things with one name are for two agents.
fn named(worked: &Worked, lines: &[Line]) -> Vec<String> {
    let is_alone = |line: &Line| lines.iter().filter(|other| other.what == line.what).count() == 1;

    let name = |line: &Line| {
        if is_alone(line) {
            line.what.clone()
        } else {
            format!("{} for {}", line.what, worked.title(&line.target))
        }
    };

    lines.iter().map(name).collect()
}

const ABLE: &str = "What Can Run Then";

/// A part with its file, for people.
pub fn place(part: &Part) -> String {
    let path = printable(part.path());

    match inside(part) {
        Some(inside) => format!("{path}, {inside}"),
        None => path,
    }
}

/// Where a part is in its file, unless it is all of it.
fn inside(part: &Part) -> Option<String> {
    match part {
        Part::File { .. } => None,
        Part::Section { name, .. } => Some(format!("section `{}`", printable(name))),
        Part::Entry { key, .. } => Some(format!("`{}`", printable(&key.join(".")))),
        Part::Item { key, .. } => Some(format!("one item of `{}`", printable(&key.join(".")))),
    }
}

/// The plan for people.
pub fn text(worked: &Worked) -> String {
    let Worked { plan, place, .. } = worked;

    let programs = |is_wanted: &dyn Fn(&Program) -> bool| {
        let programs = worked.programs.iter().filter(|program| is_wanted(program));
        let texts = programs.map(|program| program.text(place, worked.is_home, worked.is_done));

        look::groups(texts)
    };

    if worked.is_shown {
        // Nobody has read this yet.
        return programs(&|program| program.is_late);
    }

    let mut all = vec![worked.origins()];
    let installs: Vec<_> = worked.installs.iter().filter_map(Step::branch).collect();

    let is_behind = worked.installs.iter().any(Step::is_behind);

    if is_behind || worked.has_change() {
        all.push(look::listing("Programs, For All Of Your Projects", &installs));
    }

    all.extend(trees(worked));

    let moved: Vec<_> = worked
        .folders()
        .map(|(usual, real)| Branch::new(format!("{} is {}", printable(usual), printable(real))))
        .collect();

    all.push(look::listing("Folders That Are Somewhere Else", &moved));

    // As long as an edit stays, what goes away can still be there.
    let (gone, able): (Vec<_>, Vec<_>) = ability_lines(plan)
        .zip(&plan.abilities)
        .partition(|(_, change)| change.action == Action::Remove && !change.is_unsure);

    for (head, lines) in [(ABLE, able), ("What Can Run No More", gone)] {
        let lines =
            lines.iter().map(|(line, _)| line.ability(&worked.title(&line.target), MOST_LETTERS));

        all.push(look::listing(head, &lines.collect::<Vec<_>>()));
    }

    all.push(look::listing("Left Alone", &noted(&plan.notes)));

    for one in &worked.absent {
        let Absent { title, program, command, page, .. } = one;
        let title = printable(title);

        all.push(format!(
            "{WARN}Warning{WARN:#}: there is no `{program}` here. This official command installs {title}. Keela does not run it, because \
             it is a script without a checksum.\n{command}\n{DIM}See {page}{DIM:#}"
        ));
    }

    for one in &worked.strayed {
        let Strayed { title, variable, folder, is_file, real, .. } = one;
        let begin = format!("{WARN}Warning{WARN:#}: `{variable}` is set, so {}", printable(title));
        let at = printable(&place.path_of(folder).display().to_string());

        if *is_file {
            all.push(format!(
                "{begin} looks for {folder} somewhere else than Keela writes it, which is {at}. That file cannot be moved with \
                 Keela, so what the setup has in it does not arrive until the variable is gone."
            ));

            continue;
        }

        all.push(match real {
            Some(real) => {
                let path = shells::word(&real.display().to_string());
                let (path, real) = (printable(&path), printable(&real.display().to_string()));

                format!(
                    "{begin} looks in {real}, and Keela writes to {at}. When that is the folder that you use, run \
                     `keela folder add {folder} {path}`."
                )
            }

            None => format!(
                "{begin} can look somewhere else than in {at}, where Keela writes. `keela folder add {folder} PATH` says where."
            ),
        });
    }

    for Hidden { path, by, is_new, why, setup, .. } in &plan.hidden {
        let shown = |text: &str| brief(&printable(text), MOST_LETTERS);
        let (path, by, why) = (shown(path), shown(by), shown(why));

        if *is_new {
            all.push(format!(
                "{WARN}Warning{WARN:#}: {by} is new, and hides {path}. {why}. Move what it still needs from {path} into the setup."
            ));

            continue;
        }

        let advice = match setup {
            // Whoever moves it away would only have it back with the next apply.
            Some(setup) => {
                format!("Keela wrote it for {}. Take it out there", shown(setup))
            }

            None => format!("Move {by} away"),
        };

        all.push(format!(
            "{WARN}Warning{WARN:#}: {by} hides {path}. {why}. {advice}, so that what the setup says counts."
        ));
    }

    for one in &plan.exposed {
        all.push(format!("{WARN}Warning{WARN:#}: {}", exposed(&worked.place, one)));
    }

    let mut conflicts: Vec<_> = noted(plan.conflicts.iter().take(MOST_CONFLICTS));

    if let Some(more) = plan.conflicts.len().checked_sub(MOST_CONFLICTS).filter(|more| *more > 0) {
        conflicts.push(Branch::new(format!("{}, which `--json` names", count(more, "more thing"))));
    }

    all.push(look::listing("In The Way", &conflicts));
    all.push(programs(&|_| true));

    let unread = worked.unread();

    for (name, why) in &unread {
        let why = printable(why);

        all.push(if plan.missing.contains(name) {
            format!("Missing the value of `{name}`: {why}.")
        } else {
            format!(
                "The value of `{name}` was used here before, so what could show it is covered: {why}."
            )
        });
    }

    let names = plan.missing.iter().filter(|name| !unread.contains_key(name.as_str()));
    let names: Vec<_> = names.map(|name| format!("`{}`", printable(name))).collect();

    if !names.is_empty() {
        all.push(format!(
            "Missing the value of {}. An environment variable with the same name has to have it, or `keela secret \
             add` says where it is in a password manager.",
            names.join(", ")
        ));
    }

    look::groups(all)
}

/// Git without the setting by which a repository that came as an archive can start a program.
const GIT: &str = "git -c core.fsmonitor=false";

/// Who can get to a secret, and what somebody does about it.
fn exposed(place: &Placed, one: &Exposed) -> String {
    let shown = printable(&one.path);

    // Somebody copies it into a shell, and a plugin chose the path.
    let is_plain = |text: &str| {
        text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._/-".contains(&byte))
            && !text.starts_with('-')
    };

    let command = |words: &str, path: &str| {
        if is_plain(path) { format!("{words} {}", printable(path)) } else { words.to_owned() }
    };

    let folder = if one.folder.is_empty() {
        "this folder".to_owned()
    } else {
        format!("the folder {}", printable(&place.name_of(&one.folder)))
    };

    let ignore = format!("write `/{}` into its `.gitignore`", printable(one.name()));

    match one.to {
        Exposure::Tracked => format!(
            "Git has {shown}, and a secret of this setup goes there. In {folder}, take it out with `{}`, which leaves the file \
             where it is, and {ignore}. Whoever has an old commit still has what was in it.",
            command(&format!("{GIT} rm --cached -f"), one.name())
        ),

        Exposure::Unignored => format!(
            "Git does not ignore {shown}, and a secret of this setup goes there. In {folder}, {ignore}, so that nobody commits it."
        ),

        Exposure::Unsure => format!(
            "Git cannot say whether it takes {shown}, and a secret of this setup goes there. In {folder}, `{GIT} status` says why."
        ),

        Exposure::Readable => format!(
            "Others on this computer can read {shown}, and a secret of this setup goes there. In this folder, close it with `{}`.",
            command("chmod go-r", &place.name_of(&one.path))
        ),
    }
}

/// The commands that are left to a person. They show once something changes, or when somebody asks, and never
/// before everything is as the setup says: some of them take whatever is in a file.
pub fn commands(worked: &Worked) -> String {
    let mut all = Vec::new();

    let is_free = worked.is_free().is_ok() && worked.plan.missing.is_empty();
    let root = printable(&worked.place.root.display().to_string());

    let targets: BTreeSet<_> = worked.left().map(|left| &left.target).collect();

    for target in targets {
        let mut undone = worked.left().filter(|left| left.target == *target && left.is_undo);
        let has_undo = undone.next().is_some();
        let is_touched = has_undo || worked.is_touched(target);

        let is_asked = worked.has_commands || (is_touched && is_free);

        // What is in the way was said already.
        if !is_asked {
            continue;
        }

        let is_held = worked.is_held(target);

        // It takes no edit along, and nobody would see it again.
        if is_held && worked.left().any(|left| left.target == *target && !left.is_undo) {
            all.push(not_yet(worked, target));
        }

        if is_held && !has_undo {
            continue;
        }

        let begin = if is_touched && !worked.is_done {
            "Once this is applied, run them"
        } else {
            "Run them"
        };

        let mut notes = vec![format!("{begin} in {root}, because Keela runs none of them.")];

        let shared: Vec<_> = worked.shared(target).into_iter().map(printable).collect();

        // What somebody else put there is not Keela's to judge, and an edit can be theirs by now.
        if !shared.is_empty() && !is_held {
            notes.push(format!(
                "A command can take a whole file, also what others wrote into {}.",
                brief(&shared.join(" and "), MOST_LETTERS)
            ));
        }

        let mine = worked.left().filter(|left| left.target == *target);

        let mine = mine.filter(|left| left.is_undo || !is_held).map(|left| {
            let Some(Command { why, when, .. }) = &left.command else {
                return Branch::new("One is not shown, because it has the value of a secret in it");
            };

            // Enough blanks would push the end into a line of its own, which looks like a command.
            let shown = |text: &str| brief(&printable(text), MOST_LETTERS);
            let line = left.command.as_ref().map(Command::line).unwrap_or_default();

            Branch::with(
                printable(&line),
                [
                    format!("{DIM}When: {}{DIM:#}", shown(when)),
                    format!("{DIM}Why: {}{DIM:#}", shown(why)),
                ],
            )
        });

        let head = format!("Left To You For {}", worked.title(target));

        all.push(look::listing(&head, &mine.collect::<Vec<_>>()));
        all.push(notes.join("\n"));
    }

    if worked.has_commands && worked.left().next().is_none() {
        all.push("No command is left to you.".to_owned());
    }

    look::groups(all)
}

/// Why nobody should run the commands of a target now.
fn not_yet(worked: &Worked, target: &str) -> String {
    let title = worked.title(target);
    let begin = format!("Something is left to you for {title}, but not yet: first");

    match worked.elsewhere(target) {
        Some(Elsewhere { path, source }) => {
            let (path, source) = (printable(path), printable(source));

            format!(
                "{begin} {path} has to be as {source} says, too. Somebody changed that part of it, and \
                 `keela plan` with that setup shows it. When you have no such setup any more, `keela remove` with \
                 its name does it."
            )
        }

        None => format!(
            "{begin} everything has to be as the setup says. Then `keela plan --commands` shows it."
        ),
    }
}

/// The same with the programs that take a file.
pub fn summary_of(worked: &Worked) -> String {
    let mut summary = summary(worked);

    if let Some(installs) = install::summary(&worked.installs, worked.is_done) {
        summary = match (worked.is_done, summary == NOTHING) {
            (true, true) => look::done(&installs),
            // The files come first, unless there is only something to say about an edit.
            (true, false) if worked.has_file_change() => format!("{summary}\n{installs}"),
            (true, false) => format!("{}\n{summary}", look::done(&installs)),
            (false, true) => format!("{installs}\nNo file to change."),
            (false, false) => format!("{installs}\n{summary}"),
        };
    }

    let acts = worked.programs.iter().filter(|program| program.is_act());
    let titles: BTreeSet<_> = acts.map(|program| printable(&program.title)).collect();

    if titles.is_empty() {
        let is_behind = worked.installs.iter().any(Step::is_behind);

        // The warning above it says what a person does.
        return if is_behind && summary == NOTHING {
            "Nothing that Keela can change.".to_owned()
        } else {
            summary
        };
    }

    let titles = titles.into_iter().collect::<Vec<_>>().join(" and ");
    let summary = if summary == NOTHING { "No file to change." } else { &summary };

    format!("{summary}\nThen {titles} to set up.")
}

const NOTHING: &str = "Nothing to change.";

/// How much changes, or did already, and what is not as the setup says after that.
fn summary(worked: &Worked) -> String {
    let Worked { plan, place, given, is_done, .. } = worked;
    let root = printable(&place.root.display().to_string());
    let number = |action| plan.changes.iter().filter(|change| change.action == action).count();
    let (added, changed) = (number(Action::Add), number(Action::Change));
    let removed = number(Action::Remove);

    let is_change = worked.has_file_change() || !plan.conflicts.is_empty();
    let edited = [edits(plan), leftovers(plan, given.is_removal)];

    // The paths of edits begin in this folder, so it shows for them, too.
    let has_more = is_change || edited.iter().any(Option::is_some);

    let counts = has_more.then(|| match (is_change, is_done) {
        (true, true) => {
            done(worked, [(added, "added"), (changed, "changed"), (removed, "removed")])
        }

        (false, true) => format!("No file was changed in {root}."),

        (_, false) => {
            format!("{added} to add, {changed} to change, {removed} to remove in {root}.")
        }
    });

    let deleted = plan.changes.iter().filter(|change| change.was_deleted).count();

    let deleted = (deleted > 0).then(|| {
        let end = match (deleted, *is_done) {
            (1, false) => "comes back",
            (1, true) => "is back",
            (_, false) => "come back",
            (_, true) => "are back",
        };

        format!("{} deleted outside Keela, and {end}.", things(deleted))
    });

    let all: Vec<_> = [counts, deleted].into_iter().chain(edited).flatten().collect();

    if all.is_empty() { NOTHING.to_owned() } else { all.join("\n") }
}

/// What there is to say about files.
fn noted<'n>(notes: impl IntoIterator<Item = &'n Note>) -> Vec<Branch> {
    let branch = |Note { path, why }: &Note| {
        Branch::with(printable(path), [agree::sentence(&printable(why))])
    };

    look::gather(notes.into_iter().map(branch))
}

/// Which agents have the setup now, and which had it.
fn done(worked: &Worked, numbers: [(usize, &str); 3]) -> String {
    let wanted: BTreeSet<_> = worked.given.wanted.iter().map(|one| &one.target).collect();

    let parts = worked.plan.changes.iter().map(|change| &change.target);

    let touched: BTreeSet<_> =
        parts.chain(worked.plan.abilities.iter().map(|change| &change.target)).collect();

    let (given, taken): (Vec<_>, Vec<_>) =
        touched.into_iter().partition(|target| wanted.contains(target));

    let titles = |targets: &[&String]| {
        listed(&targets.iter().map(|target| worked.title(target)).collect::<Vec<_>>())
    };

    let setup = format!("the setup `{}`", printable(&worked.place.section));

    let what = match (given.is_empty(), taken.is_empty()) {
        (false, true) => format!("Gave {setup} to {}", titles(&given)),
        (true, _) => format!("Took {setup} away from {}", titles(&taken)),

        (false, false) => {
            format!("Gave {setup} to {}, and took it away from {}", titles(&given), titles(&taken))
        }
    };

    let numbers = numbers.iter().filter(|(number, _)| *number > 0);
    let numbers: Vec<_> = numbers.map(|(number, word)| format!("{number} {word}")).collect();

    let with =
        if numbers.is_empty() { String::new() } else { format!(", with {}", listed(&numbers)) };

    // Whoever answered the question read it a moment ago.
    let at = if worked.is_shown {
        String::new()
    } else {
        format!(" in {}", printable(&worked.place.root.display().to_string()))
    };

    look::done(&format!("{what}{with}{at}."))
}

/// Things as they stand in a sentence.
pub fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The edits in the place of something that the setup has. As long as they stay, the files say something else.
fn edits(plan: &Plan) -> Option<String> {
    let edits: Vec<_> = plan.kept().filter(|drift| drift.action != Action::Remove).collect();
    let files: BTreeSet<_> = edits.iter().map(|drift| drift.part.path()).collect();

    let what = match files.first()? {
        path if files.len() == 1 => format!("{} is", brief(&printable(path), MOST_LETTERS)),
        _ => format!("{} are", count(files.len(), "file")),
    };

    let stay = if edits.len() == 1 { "stays as it is" } else { "stay as they are" };

    Some(format!(
        "{what} not what the setup says: {} changed outside Keela, and {stay}.",
        things(edits.len())
    ))
}

/// The edits of what the setup has no more. An item of a list has no name to choose it by, so it belongs to whoever
/// made it, and so does everything once the whole setup goes away.
fn leftovers(plan: &Plan, is_removal: bool) -> Option<String> {
    let parts = plan.kept().filter(|drift| drift.action == Action::Remove).count();

    let known = if is_removal { 0 } else { parts };

    let theirs = parts - known + plan.edited_items;

    let stay = |number| if number == 1 { "stays" } else { "stay" };

    let known = (known > 0).then(|| {
        let what = if known == 1 { "it" } else { "each" };

        format!(
            "{} changed outside Keela that the setup has no more, and {}. Remove {what} with `--overwrite`, or put \
             {what} back into the setup.",
            things(known),
            stay(known)
        )
    });

    let theirs = (theirs > 0).then(|| {
        format!("{} changed outside Keela, and {} as yours.", things(theirs), stay(theirs))
    });

    let all: Vec<_> = known.into_iter().chain(theirs).collect();

    (!all.is_empty()).then(|| all.join(" "))
}

fn things(number: usize) -> String {
    format!("{} {}", count(number, "thing"), if number == 1 { "was" } else { "were" })
}
