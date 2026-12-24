//! Shows what a setup would change where agents read it, and changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use anstyle::{AnsiColor, Style};
use keela_compiler::Setup;

use keela_host::{
    AbilityChange, Action, Change, Note, Ownership, Part, Plan, PlanRequest, Wanted, checksum,
    home, plan, print_text, printable, read_up_to, real, recover, working_folder, write_whole,
};

use keela_target::{Description, Scope, abilities};
use keela_types::Project;
use serde::{Deserialize, Serialize};

use crate::report::{Report, count};
use crate::{check, generate};

/// The version of a saved plan. An `apply` that reads another one refuses it.
pub const VERSION: u32 = 1;

/// More than any plan has.
pub const MOST_BYTES: u64 = 16_000_000;

const DIM: Style = Style::new().dimmed();

/// What to plan, and where to keep the plan.
pub struct Wish {
    pub target: Option<String>,
    pub is_home: bool,
    pub output: Option<PathBuf>,
    /// Whether the plan will be done right away, so an interrupted one can be put back first.
    pub is_change: bool,
}

/// A plan with everything that it was made from.
pub struct Worked {
    pub plan: Plan,
    pub root: PathBuf,
    pub saved: Saved,
    /// Where the plan is kept, when somebody asked for that.
    pub file: Option<PathBuf>,
    /// Nobody else can change anything as long as this is here.
    pub ownership: Ownership,
    pub is_done: bool,
    /// Whether somebody saw it already, with a question below.
    pub is_shown: bool,
}

/// A plan in a file. It is no list of orders: `keela apply` plans again, and goes on only when
/// everything is still the same. So whoever changes the file can stop an apply, and not steer it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub plan: u32,
    pub keela: String,
    /// The folder of the project or of the person.
    pub root: String,
    pub setup: String,
    pub target: Option<String>,
    pub home: bool,
    /// The checksum of the setup with every file that it uses.
    pub source: String,
    /// The checksum of each plugin.
    pub plugins: BTreeMap<String, String>,
    /// The checksum of what the plugins propose, in which a secret is only a name.
    pub proposal: String,
    /// The files that will change.
    pub files: BTreeMap<String, SavedFile>,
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

pub fn run(file: &Path, wish: &Wish) -> Report {
    let mut report = Report::new("plan");

    if let Some(worked) = work_out(file, wish, &mut report) {
        finish(worked, wish, &mut report);
    }

    report
}

fn finish(mut worked: Worked, wish: &Wish, report: &mut Report) {
    report.summary = format!(
        "{}{}",
        summary(&worked.plan, false),
        if worked.has_change() { " Nothing is changed yet." } else { "" }
    );

    if let Err(why) = worked.is_free() {
        report.stop(why);
    } else if let Some(output) = &wish.output {
        match save(output, &worked.saved) {
            Ok(()) => worked.file = Some(output.clone()),
            Err(why) => report.stop(why),
        }
    }

    if let Some(file) = &worked.file {
        let _ = write!(report.summary, "\nKept as {}.", printable(&file.display().to_string()));
    }

    report.planned = Some(worked);
}

impl Worked {
    pub fn has_change(&self) -> bool {
        !self.plan.changes.is_empty() || !self.plan.abilities.is_empty()
    }

    /// Whether nothing is in the way.
    pub fn is_free(&self) -> Result<(), String> {
        match self.plan.conflicts.len() {
            0 => Ok(()),

            found => {
                Err(format!("{} in the way, so this cannot be applied yet", count(found, "thing")))
            }
        }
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

    let worked = place.and_then(|place| {
        let targets = targets_of(file, &place, &project, &setup, chosen)?;
        let mut wanted = Vec::new();
        let mut plugins = BTreeMap::new();

        for target in targets {
            let blocks = generate::blocks_for(&setup, target, chosen.is_some());
            let scope = if wish.is_home { Scope::Home } else { Scope::Project };

            let (outputs, sha256) = generate::outputs_of(target, scope, &blocks)?;

            plugins.insert(target.name.clone(), sha256);

            wanted.push(Wanted {
                target: target.name.clone(),
                outputs,
                abilities: abilities(&blocks, target),
            });
        }

        compare(place, wish, sum_of(&project), plugins, &wanted)
    });

    worked.map_err(|why| report.stop(why)).ok()
}

/// Works out how a setup goes away. Its file is not read, so it can be broken or gone.
pub fn work_out_removal(file: &Path, wish: &Wish, report: &mut Report) -> Result<Worked, String> {
    let place = place_of(file, wish, report)?;

    if place.is_here(wish.target.as_deref()) {
        return compare(place, wish, String::new(), BTreeMap::new(), &[]);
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
struct Placed {
    root: PathBuf,
    /// The whole path of the setup without a link, by which the record knows it.
    source: String,
    /// The path as somebody gave it, but from the root of the disk.
    setup: String,
    section: String,
    ownership: Ownership,
}

impl Placed {
    fn is_here(&self, target: Option<&str>) -> bool {
        let is_of = |one: &str| target.is_none_or(|target| target == one);
        let mut owned = self.ownership.owned().iter();

        owned.any(|owned| {
            let mut targets = owned.shared_with.iter().chain([&owned.target]);

            owned.source == self.source && targets.any(|target| is_of(target))
        })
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
        return Err(
            "an earlier change ended in the middle. `keela apply` and `keela remove` put its \
                    files back before they do anything else"
                .to_owned(),
        );
    }

    Ok(Placed {
        source: text(&real)?,
        setup: text(&whole)?,
        section: section.to_owned(),
        ownership,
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

fn compare(
    place: Placed,
    wish: &Wish,
    sum: String,
    plugins: BTreeMap<String, String>,
    wanted: &[Wanted],
) -> Result<Worked, String> {
    let Placed { root, source, setup, section, ownership } = place;

    let request = PlanRequest {
        root: &root,
        source: &source,
        section: &section,
        wanted,
        only: wish.target.as_deref(),
    };

    let plan = plan(&request, &ownership, |name| std::env::var(name).ok())
        .map_err(|error| format!("cannot open {}: {error}", root.display()))?;

    let proposal = wanted.iter().map(|wanted| &wanted.outputs).collect::<Vec<_>>();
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
        setup,
        target: wish.target.clone(),
        home: wish.is_home,
        source: sum,
        plugins,
        proposal: checksum(&proposal),
        files: files.collect(),
        changes: lines(&plan).into_iter().map(|line| line.plain()).collect(),
        missing: plan.missing.clone(),
    };

    Ok(Worked { plan, root, saved, file: None, ownership, is_done: false, is_shown: false })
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

/// One line about something that changes.
pub struct Line {
    action: Action,
    what: String,
    more: String,
}

impl Line {
    fn plain(&self) -> String {
        format!("{} {}{}", word(self.action), self.what, self.more)
    }

    /// The mark and the word say the same as the color.
    fn colored(&self, most: usize) -> String {
        let (mark, color) = match self.action {
            Action::Add => ('+', AnsiColor::Green),
            Action::Change => ('~', AnsiColor::Yellow),
            Action::Remove => ('-', AnsiColor::Red),
        };

        let style = color.on_default();
        let Self { action, what, more } = self;
        let (what, more) = (brief(what, most), brief(more, most));

        format!("  {style}{mark} {:<6}{style:#}  {what}{DIM}{more}{DIM:#}", word(*action))
    }
}

/// The most letters of a part that a plan shows.
const MOST_LETTERS: usize = 400;

/// A text that cannot push the others away: it says how many blanks are in a row, and how much of it is
/// left out. The plan as JSON has all of it.
fn brief(text: &str, most: usize) -> String {
    const MOST_BLANKS: usize = 2;
    const END: usize = 100;

    // One of them is a letter of Braille without a dot.
    let is_blank = |letter: char| letter.is_whitespace() || letter == '\u{2800}';
    let mut short = String::new();
    let mut rest = text;

    while let Some(start) = rest.find(is_blank) {
        let blanks = &rest[start..];
        let end = blanks.find(|letter| !is_blank(letter)).unwrap_or(blanks.len());
        let number = blanks[..end].chars().count();

        short.push_str(&rest[..start]);

        if number > MOST_BLANKS {
            let _ = write!(short, " [{number} blanks] ");
        } else {
            short.push_str(&blanks[..end]);
        }

        rest = &blanks[end..];
    }

    short.push_str(rest);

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

/// Every change, first where it goes and then what can happen because of it.
fn lines(plan: &Plan) -> Vec<Line> {
    let parts = plan.changes.iter().map(|Change { action, target, part, secrets }| {
        let secrets: Vec<_> = secrets.iter().map(|name| format!("`{}`", printable(name))).collect();

        let gets = match secrets.as_slice() {
            [] => String::new(),
            names => format!(", gets {}", names.join(" and ")),
        };

        Line { action: *action, what: place(part), more: format!("  for {target}{gets}") }
    });

    let able = plan.abilities.iter().map(|AbilityChange { action, target, ability, before }| {
        let before = before.as_ref().map(|before| format!(", before: {}", printable(before)));

        Line {
            action: *action,
            what: printable(&format!("{} {}: {}", ability.kind.text(), ability.name, ability.does)),
            more: format!("  for {target}{}", before.unwrap_or_default()),
        }
    });

    parts.chain(able).collect()
}

/// What a setup can do from now on, line by line.
/// What a setup can do, in full, because somebody agrees to it.
pub fn abilities_of(plan: &Plan, is_shown: impl Fn(Action) -> bool) -> String {
    let lines = lines(plan).into_iter().skip(plan.changes.len());
    let lines = lines.filter(|line| is_shown(line.action));

    lines.map(|line| format!("{}\n", line.colored(usize::MAX))).collect()
}

/// A part with its file, for people.
pub fn place(part: &Part) -> String {
    let path = printable(part.path());

    match part {
        Part::File { .. } => path,
        Part::Section { name, .. } => format!("{path}, section `{}`", printable(name)),
        Part::Entry { key, .. } => format!("{path}, `{}`", printable(&key.join("."))),
        Part::Item { key, .. } => format!("{path}, one item of `{}`", printable(&key.join("."))),
    }
}

/// The plan for people.
pub fn text(worked: &Worked) -> String {
    let Worked { plan, root, .. } = worked;
    let mut text = String::new();

    if worked.is_shown {
        return text;
    }

    let (parts, able) = (plan.changes.len(), plan.abilities.len());
    let lines = lines(plan);

    if parts > 0 {
        let _ = writeln!(text, "In {}", printable(&root.display().to_string()));
    }

    for (index, line) in lines.iter().enumerate() {
        if index == parts && able > 0 {
            let _ = writeln!(text, "What it can do then");
        }

        let _ = writeln!(text, "{}", line.colored(MOST_LETTERS));
    }

    for Note { path, why } in &plan.notes {
        let _ = writeln!(text, "Left alone {}: {}.", printable(path), printable(why));
    }

    for Note { path, why } in &plan.conflicts {
        let _ = writeln!(text, "In the way {}: {}.", printable(path), printable(why));
    }

    if !plan.missing.is_empty() {
        let names: Vec<_> =
            plan.missing.iter().map(|name| format!("`{}`", printable(name))).collect();

        let _ = writeln!(
            text,
            "Missing the value of {}. An environment variable with the same name has to have it.",
            names.join(", ")
        );
    }

    text
}

/// How much changes, or did already.
pub fn summary(plan: &Plan, is_done: bool) -> String {
    if plan.changes.is_empty() && plan.abilities.is_empty() {
        return "Nothing to change.".to_owned();
    }

    let number = |action| plan.changes.iter().filter(|change| change.action == action).count();
    let (added, changed) = (number(Action::Add), number(Action::Change));
    let removed = number(Action::Remove);

    if is_done {
        format!("Done: {added} added, {changed} changed, {removed} removed.")
    } else {
        format!("{added} to add, {changed} to change, {removed} to remove.")
    }
}
