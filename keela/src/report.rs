//! What a command found, for people and for other tools.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anstyle::{AnsiColor, Style};

use keela_host::{
    Action, Exposed, Exposure, Hidden, Installed, Note, Part, Recovered, Requirement, STATE,
    printable,
};

use keela_syntax::{Code, Diagnostic, EDITION, MAX_ERRORS, Position, Source};

use keela_target::{Ability, Command, Description, Left, PROTOCOL, Stands, Suspect};

use serde::Serialize;

use crate::agree;
use crate::explain::Explained;
use crate::export;
use crate::folder::Moved;
use crate::import;
use crate::install::Step;
use crate::look::{self, BOLD, Branch, DIM};
use crate::plan::{self, Placed, Worked};
use crate::secret::Stored;
use crate::snippet;
use crate::take::{Act, Program};

const RED: Style = AnsiColor::Red.on_default().bold();

/// The version of the JSON. It changes when a field goes away or means something else, and not when
/// one is added.
const VERSION: u32 = 1;

/// The result of one command.
pub struct Report {
    command: &'static str,
    /// What is wrong in the source.
    pub mistakes: Vec<Mistake>,
    /// What kept the command from doing its work.
    failures: Vec<Failure>,
    /// Why a program ended that did nothing wrong itself, such as when its output has no place.
    stopped: Option<String>,
    /// What is wrong with an installed plugin, which only matters to who needs it.
    pub doubt: Option<String>,
    /// Whether a program ran, and could print something.
    pub has_run: bool,
    /// The executable that was made.
    pub built: Option<Built>,
    /// The files that were made for targets.
    pub files: Option<Files>,
    /// What became of an earlier change that ended in the middle.
    pub recovered: Option<Recovered>,
    /// What a setup would change.
    pub planned: Option<Worked>,
    /// The setup that was written as source, or would be.
    pub exported: Option<Exported>,
    /// What was asked about, for editors.
    pub explained: Option<Explained>,
    /// What a plugin has to do, and whether it does.
    pub requirements: Vec<Requirement>,
    /// What does not reach a target, because it has nothing for it.
    pub omitted: Vec<LeftOut>,
    /// The plugins that are installed, or were just now.
    pub targets: Option<Vec<Installed>>,
    /// The targets whose plugins come with Keela, and are not installed.
    pub available: Option<Vec<String>>,
    /// The targets whose plugins now come with Keela in another version than the installed one.
    pub updates: Option<Vec<String>>,
    /// The plugin that one of them took the place of.
    pub replaced: Option<Installed>,
    /// The repositories that a project brings in.
    pub imported: Option<Vec<Imported>>,
    /// Where secrets are.
    pub secrets: Option<Vec<Stored>>,
    /// Which folders of the home are somewhere else.
    pub folders: Option<Vec<Moved>>,
    /// The files that were changed, or would be.
    pub changed: Vec<PathBuf>,
    pub unformatted: bool,
    /// Whether a plan is not what the setup says, when somebody asked for an exit code about that.
    pub differs: bool,
    /// Whether a program or a file can have more mistakes than are shown.
    pub is_cut: bool,
    /// Whether everything was looked at, so that nothing more can be wrong.
    pub is_complete: bool,
    /// One sentence for people about how it went.
    pub summary: String,
}

/// An executable, and what it may do.
#[derive(Serialize)]
pub struct Built {
    pub file: String,
    pub system: &'static str,
    pub bytes: usize,
    pub allows: Vec<String>,
}

/// What targets need for a setup.
#[derive(Serialize)]
pub struct Files {
    pub folder: String,
    /// In the folder.
    pub files: Vec<GeneratedFile>,
    pub secrets: Vec<NeededSecret>,
    /// What the setup offers that names no target.
    pub left: Vec<String>,
}

#[derive(Serialize)]
pub struct GeneratedFile {
    pub target: String,
    pub path: String,
    /// Whether other things can be in this file, where the target reads it.
    pub shared: bool,
}

/// A secret whose value somebody has to put into a file.
#[derive(Serialize)]
pub struct NeededSecret {
    pub name: String,
    pub path: String,
}

/// A repository at one commit, once its files are here.
#[derive(Serialize)]
pub struct Imported {
    pub name: String,
    pub git: String,
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub sha256: String,
    /// The branch or the tag that stood for the commit, when somebody asked for one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The commit that the source had until now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Whether it came from the network just now.
    pub fetched: bool,
    pub files: Vec<String>,
    /// What looks like source, and cannot be used. Nobody knows it when nothing was fetched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<Vec<Left>>,
}

/// A setup as source.
pub struct Exported {
    pub file: String,
    /// Whether something of the setup is missing.
    pub partial: bool,
    pub left: Vec<Left>,
    /// The names of the secrets that whoever uses it has to know.
    pub secrets: Vec<String>,
    /// What looks like a secret, and is in the text.
    pub review: Vec<Suspect>,
    /// Whether somebody was asked about that, and has seen it.
    pub is_seen: bool,
}

/// A mistake with its place, and how that place looks.
pub struct Mistake {
    file: String,
    start: Position,
    end: Position,
    snippet: String,
    diagnostic: Diagnostic,
}

struct Failure {
    file: String,
    code: Code,
    message: String,
}

#[derive(Serialize)]
struct Json<'a> {
    version: u32,
    command: &'a str,
    ok: bool,
    complete: bool,
    errors: Vec<JsonError<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stopped: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    keela: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    protocol: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    built: Option<&'a Built>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generated: Option<&'a Files>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovered: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    planned: Option<JsonPlan<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exported: Option<JsonExported<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    explained: Option<&'a Explained>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    requirements: Vec<JsonRequirement<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    omitted: Vec<JsonOmission<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    targets: Option<Vec<JsonTarget<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    available: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updates: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replaced: Option<JsonTarget<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    imported: Option<&'a [Imported]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    secrets: Option<&'a [Stored]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folders: Option<&'a [Moved]>,
}

#[derive(Serialize)]
struct JsonPlan<'a> {
    root: String,
    /// Those below `root` that are somewhere else.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    folders: Vec<Moved>,
    /// Whether the changes were made.
    done: bool,
    /// Whether what is there is not what the setup says.
    differs: bool,
    /// The repositories that a part of the setup comes from.
    imports: Vec<JsonImport<'a>>,
    changes: Vec<JsonChange<'a>>,
    drift: Vec<JsonDrift<'a>>,
    abilities: Vec<JsonAbility<'a>>,
    unchanged: usize,
    left: Vec<Left>,
    hidden: Vec<JsonHidden<'a>>,
    exposed: Vec<JsonExposed<'a>>,
    /// The folders that an agent looks for somewhere else.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    strayed: Vec<JsonStrayed<'a>>,
    /// The programs that are not there, and that only a person installs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    absent: Vec<JsonAbsent<'a>>,
    commands: Vec<JsonCommand<'a>>,
    conflicts: Vec<Left>,
    missing: Vec<&'a str>,
    /// The ones of them that a password manager did not give.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unread: Vec<Left>,
    /// The programs that take a file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    programs: Vec<JsonProgram<'a>>,
    /// The programs that come and go.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    installs: Vec<JsonStep<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

#[derive(Serialize)]
struct JsonStrayed<'a> {
    target: &'a str,
    variable: &'a str,
    folder: &'a str,
    /// Whether that is a file beside a folder.
    file: bool,
    /// Where it is, when a folder is there.
    path: Option<String>,
}

#[derive(Serialize)]
struct JsonAbsent<'a> {
    target: &'a str,
    program: &'a str,
    command: &'a str,
    page: &'a str,
}

#[derive(Serialize)]
struct JsonExposed<'a> {
    path: &'a str,
    /// The one of the repository, below `root`.
    folder: &'a str,
    to: &'static str,
}

#[derive(Serialize)]
struct JsonImport<'a> {
    name: &'a str,
    git: &'a str,
    revision: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a str>,
}

#[derive(Serialize)]
struct JsonChange<'a> {
    action: &'a str,
    target: &'a str,
    path: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    section: Option<&'a str>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    key: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    secrets: Option<Vec<&'a str>>,
    /// Whether it is there again because somebody deleted it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    deleted: bool,
}

/// What somebody changed since Keela wrote it.
#[derive(Serialize)]
struct JsonDrift<'a> {
    /// What overwriting it does.
    #[serde(flatten)]
    change: JsonChange<'a>,
    /// What `--overwrite` takes.
    name: String,
    overwritten: bool,
    diff: Vec<String>,
    /// How many lines of the difference are left out.
    more: usize,
}

/// A file that an agent reads instead of the one at `path`.
#[derive(Serialize)]
struct JsonHidden<'a> {
    target: &'a str,
    path: &'a str,
    by: &'a str,
    /// Whether the setup brings the other file.
    new: bool,
    why: &'a str,
    /// The setup that Keela wrote the other file for.
    #[serde(skip_serializing_if = "Option::is_none")]
    setup: Option<&'a str>,
}

/// What Keela does with a program that takes a file.
#[derive(Serialize)]
struct JsonProgram<'a> {
    target: &'a str,
    does: &'a str,
    /// Why the program does not get the file from Keela.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    program: Option<&'a Stands>,
    /// Where the program is.
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    /// Whether it was set up already, and not by this setup.
    takes_over: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<&'a str>,
    /// The settings that get another value, those that the file does not name, and those that somebody changed.
    different: &'a [String],
    others: &'a [String],
    edits: Vec<JsonEdit<'a>>,
    runs: Vec<String>,
}

/// A program that comes or goes.
#[derive(Serialize)]
struct JsonStep<'a> {
    action: &'a str,
    target: &'a str,
    version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    install: Option<JsonInstalling<'a>>,
    /// Why nobody knows whether it runs, when it goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    unsure: Option<&'a str>,
}

#[derive(Serialize)]
struct JsonInstalling<'a> {
    /// Whether the setup wants the newest one.
    latest: bool,
    sha256: &'a str,
    /// The host that it comes from.
    from: &'a str,
    /// Where it will be called.
    path: String,
    commands: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<JsonFound<'a>>,
    /// What moves aside for it.
    moves: Vec<String>,
    /// The other setups that have it, too.
    shared: &'a BTreeSet<String>,
    /// Whether a newer one could have been here before.
    may_go_back: bool,
    /// Whether its folder is in `PATH`.
    found: bool,
}

#[derive(Serialize)]
struct JsonFound<'a> {
    path: String,
    version: Option<&'a str>,
    /// Whether Keela installed it.
    keela: bool,
}

impl<'a> JsonStep<'a> {
    fn new(step: &'a Step) -> Option<Self> {
        match step {
            Step::Install(one) => Some(Self {
                action: "install",
                target: &one.target,
                version: &one.version,

                install: Some(JsonInstalling {
                    latest: one.is_latest,
                    sha256: &one.sha256,
                    from: &one.host,
                    path: one.at.display().to_string(),
                    commands: &one.commands,

                    before: one.before.as_ref().map(|found| JsonFound {
                        path: found.path.display().to_string(),
                        version: found.version.as_deref(),
                        keela: found.is_ours,
                    }),

                    moves: one.moved.iter().map(|path| path.display().to_string()).collect(),
                    shared: &one.others,
                    may_go_back: one.may_go_back,
                    found: one.is_on_path,
                }),

                unsure: None,
            }),

            Step::Remove { target, program, unsure, .. } => Some(Self {
                action: "remove",
                target,
                version: &program.version,
                install: None,
                unsure: unsure.as_deref(),
            }),

            Step::Behind { target, wanted, .. } => {
                Some(Self { action: "leave", target, version: wanted, install: None, unsure: None })
            }

            Step::Join { .. } | Step::Leave(_) => None,
        }
    }
}

#[derive(Serialize)]
struct JsonEdit<'a> {
    /// What `--overwrite` takes.
    name: &'a str,
    overwritten: bool,
}

/// A command that Keela never runs.
#[derive(Serialize)]
struct JsonCommand<'a> {
    target: &'a str,
    /// Nothing, when it has the value of a secret in it.
    #[serde(flatten)]
    command: Option<&'a Command>,
    /// The files that others can write into, too.
    shared: BTreeSet<&'a str>,
    /// Whether something changes for its target, and nothing there is in the way or something else.
    due: bool,
}

#[derive(Serialize)]
struct JsonAbility<'a> {
    action: &'a str,
    target: &'a str,
    #[serde(flatten)]
    ability: &'a Ability,
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<&'a str>,
    /// Whether an edit that stays leaves open what is there.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unsure: bool,
}

impl<'a> JsonChange<'a> {
    fn new(action: Action, target: &'a str, part: &'a Part, secrets: Option<Vec<&'a str>>) -> Self {
        Self {
            action: plan::word(action),
            target,
            path: part.path(),

            section: match part {
                Part::Section { name, .. } => Some(name),
                _ => None,
            },

            key: match part {
                Part::Entry { key, .. } | Part::Item { key, .. } => key,
                _ => &[],
            },

            secrets,
            deleted: false,
        }
    }
}

impl<'a> JsonProgram<'a> {
    fn new(program: &'a Program, place: &Placed) -> Self {
        let why = match &program.act {
            Act::Leave(why) | Act::Stop(why) => Some(&**why),
            _ => None,
        };

        let edits = program
            .edits
            .iter()
            .map(|edit| JsonEdit { name: &edit.name, overwritten: edit.is_overwritten });

        Self {
            target: &program.target,
            does: program.does(),
            why,
            program: program.stands.as_ref(),
            path: program.path().map(|path| path.display().to_string()),
            takes_over: program.takes_over.is_some(),
            from: program.takes_over.as_ref().and_then(Option::as_deref),
            different: &program.different,
            others: &program.others,
            edits: edits.collect(),
            runs: program.runs(place),
        }
    }
}

impl<'a> From<&'a Worked> for JsonPlan<'a> {
    fn from(worked: &'a Worked) -> Self {
        let Worked { plan: planned, place, file, is_done, .. } = worked;

        let notes = |notes: &[Note]| {
            let note = |Note { path, why }: &Note| Left { what: path.clone(), why: why.clone() };

            notes.iter().map(note).collect()
        };

        let imports = worked.imports().iter().map(|import| JsonImport {
            name: &import.name,
            git: &import.git,
            revision: &import.revision,
            folder: import.folder.as_deref(),
        });

        let unread = worked.unread().into_iter();
        let unread = unread.map(|(name, why)| Left { what: name, why });

        let changes = planned.changes.iter().map(|change| {
            let secrets = change.secrets.iter().map(String::as_str).collect();

            JsonChange {
                deleted: change.was_deleted,
                ..JsonChange::new(change.action, &change.target, &change.part, Some(secrets))
            }
        });

        let drift = planned.drift.iter().map(|drift| JsonDrift {
            change: JsonChange::new(drift.action, &drift.target, &drift.part, None),
            name: drift.part.name(),
            overwritten: drift.is_overwritten,

            diff: drift
                .diff
                .lines
                .iter()
                .map(|line| format!("{} {}", if line.is_new { '+' } else { '-' }, line.text))
                .collect(),

            more: drift.diff.more,
        });

        let abilities = planned.abilities.iter().map(|change| JsonAbility {
            action: plan::word(change.action),
            target: &change.target,
            ability: &change.ability,
            before: change.before.as_deref(),
            unsure: change.is_unsure,
        });

        let hidden =
            planned.hidden.iter().map(|Hidden { target, path, by, is_new, why, setup }| {
                JsonHidden { target, path, by, new: *is_new, why, setup: setup.as_deref() }
            });

        let exposed = planned.exposed.iter().map(|Exposed { path, to, folder }| JsonExposed {
            path,
            folder,
            to: match to {
                Exposure::Tracked => "git",
                Exposure::Unignored => "next_commit",
                Exposure::Unsure => "unknown",
                Exposure::Readable => "computer",
            },
        });

        let strayed = worked.strayed.iter().map(|one| JsonStrayed {
            target: &one.target,
            variable: &one.variable,
            folder: &one.folder,
            file: one.is_file,
            path: one.real.as_ref().map(|path| path.display().to_string()),
        });

        let absent = worked.absent.iter().map(|one| JsonAbsent {
            target: &one.target,
            program: &one.program,
            command: &one.command,
            page: &one.page,
        });

        let commands = worked.commands().map(|(left, due)| JsonCommand {
            target: &left.target,
            command: left.command.as_ref(),
            shared: worked.shared(&left.target),
            due,
        });

        Self {
            root: place.root.display().to_string(),
            folders: worked.folders().map(Moved::from).collect(),
            done: *is_done,
            differs: worked.differs(),
            imports: imports.collect(),
            changes: changes.collect(),
            drift: drift.collect(),
            abilities: abilities.collect(),
            unchanged: planned.unchanged,
            left: notes(&planned.notes),
            hidden: hidden.collect(),
            exposed: exposed.collect(),
            strayed: strayed.collect(),
            absent: absent.collect(),
            commands: commands.collect(),
            conflicts: notes(&planned.conflicts),
            missing: planned.missing.iter().map(String::as_str).collect(),
            unread: unread.collect(),
            programs: worked.programs.iter().map(|one| JsonProgram::new(one, place)).collect(),
            installs: worked.installs.iter().filter_map(JsonStep::new).collect(),
            file: file.as_ref().map(|file| file.display().to_string()),
        }
    }
}

#[derive(Serialize)]
struct JsonExported<'a> {
    file: &'a str,
    partial: bool,
    left: &'a [Left],
    secrets: &'a [String],
    review: Vec<JsonSuspect<'a>>,
}

#[derive(Serialize)]
struct JsonSuspect<'a> {
    place: &'a str,
    why: &'a str,
}

impl<'a> From<&'a Exported> for JsonExported<'a> {
    fn from(Exported { file, partial, left, secrets, review, .. }: &'a Exported) -> Self {
        let review = review.iter().map(|Suspect { place, why }| JsonSuspect { place, why });

        Self { file, partial: *partial, left, secrets, review: review.collect() }
    }
}

#[derive(Serialize)]
struct JsonError<'a> {
    code: &'a str,
    message: &'a str,
    help: Option<&'a str>,
    file: &'a str,
    start: Option<JsonPlace>,
    end: Option<JsonPlace>,
    explanation: String,
}

#[derive(Serialize)]
struct JsonRequirement<'a> {
    name: &'a str,
    met: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<&'a str>,
}

/// The same as `agree::sentence`, but not for a name such as `main.keela`, which is written as it is.
fn begun(text: &str) -> String {
    let first = text.split([' ', ',', ':']).next().unwrap_or_default();

    if first.bytes().all(|letter| letter.is_ascii_lowercase()) {
        agree::sentence(text)
    } else {
        text.to_owned()
    }
}

/// Something in a setup that a target has nothing for.
pub struct LeftOut {
    pub target: String,
    pub what: String,
    pub file: String,
    pub start: Position,
}

/// What targets leave out of a setup.
pub fn left_out(omitted: &[LeftOut]) -> String {
    let line = |LeftOut { target, what, file, start }: &LeftOut| {
        let (what, file) = (look::code(&printable(what)), printable(file));

        Branch::with(target, [format!("{what} {DIM}at {file}:{start}{DIM:#}")])
    };

    look::listing("Left Out", &look::gather(omitted.iter().map(line)))
}

#[derive(Serialize)]
struct JsonOmission<'a> {
    target: &'a str,
    what: &'a str,
    file: &'a str,
    start: JsonPlace,
}

#[derive(Serialize)]
struct JsonTarget<'a> {
    name: &'a str,
    title: &'a str,
    version: &'a str,
    sha256: &'a str,
    from: &'a str,
    /// The programs whose commands it can show.
    programs: &'a [String],
    /// The commands that Keela can run for it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    runs: Vec<String>,
    /// The programs that Keela can install for it, where they come from, and the only hosts that it asks for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    installs: Option<JsonInstall<'a>>,
}

#[derive(Serialize)]
struct JsonInstall<'a> {
    commands: Vec<&'a str>,
    from: BTreeSet<&'a str>,
    hosts: &'a [String],
}

impl<'a> From<&'a Installed> for JsonTarget<'a> {
    fn from(installed: &'a Installed) -> Self {
        let Installed { description, sha256, from, .. } = installed;
        let Description { name, title, version, programs, takes, install, .. } = description;

        let runs = takes
            .iter()
            .flat_map(|takes| takes.steps.iter().flat_map(|step| step.lines(&takes.program)));

        let asks = install
            .iter()
            .map(|install| format!("{} {}", install.program, install.version.join(" ")));

        let needs = install.iter().filter_map(|install| install.needs.as_ref());
        let node = needs.map(|_| "node --version".to_owned());

        let runs = asks.chain(node).chain(runs).collect();

        let installs = install.as_ref().map(|install| JsonInstall {
            commands: install.commands.iter().map(|command| &*command.name).collect(),
            from: install.sources(),
            hosts: &install.hosts,
        });

        Self { name, title, version, sha256, from, programs, runs, installs }
    }
}

#[derive(Serialize)]
struct JsonPlace {
    line: usize,
    column: usize,
}

impl From<Position> for JsonPlace {
    fn from(position: Position) -> Self {
        Self { line: position.line, column: position.column }
    }
}

impl Mistake {
    pub fn new(file: &Path, source: &Source, diagnostic: Diagnostic) -> Self {
        Self {
            file: file.display().to_string(),
            start: source.position(diagnostic.span.start),
            end: source.position(diagnostic.span.end),
            snippet: snippet::draw(source, diagnostic.span, RED, DIM),
            diagnostic,
        }
    }
}

impl Mistake {
    /// The place, the line with a mark below what is wrong, and what helps.
    fn text(&self) -> String {
        let Self { file, start, snippet, diagnostic, .. } = self;
        let file = printable(file);
        let message = printable(&diagnostic.message);
        let code = diagnostic.code.text();

        let help =
            diagnostic.help.as_ref().map(|help| format!("{}.", look::code(&printable(help))));

        format!(
            "{DIM}{file}:{start}:{DIM:#} {BOLD}{message}{BOLD:#} {RED}[{code}]{RED:#}\n{snippet}{}",
            help.unwrap_or_default()
        )
    }
}

/// A plugin, and what Keela does for it.
fn plugin(installed: &Installed) -> Branch {
    let Installed { description, sha256, from, .. } = installed;
    let Description { name, title, version, programs, .. } = description;

    let shows =
        (!programs.is_empty()).then(|| format!("shows you commands of {}", programs.join(", ")));

    let more = shows.into_iter().chain(agree::run_by_keela(description));
    let more = more.map(|line| agree::sentence(&printable(&line)));

    let from = format!("{DIM}From {}{DIM:#}", printable(from));
    let sum = format!("{DIM}sha256 {sha256}{DIM:#}");

    Branch::with(
        format!("{BOLD}{name}{BOLD:#}"),
        std::iter::once(format!("{title} {version}")).chain(more).chain([from, sum]),
    )
}

impl Report {
    pub fn new(command: &'static str) -> Self {
        Self {
            command,
            mistakes: Vec::new(),
            failures: Vec::new(),
            stopped: None,
            doubt: None,
            has_run: false,
            built: None,
            files: None,
            recovered: None,
            planned: None,
            exported: None,
            explained: None,
            requirements: Vec::new(),
            omitted: Vec::new(),
            targets: None,
            available: None,
            updates: None,
            replaced: None,
            imported: None,
            secrets: None,
            folders: None,
            changed: Vec::new(),
            unformatted: false,
            differs: false,
            is_cut: false,
            is_complete: true,
            summary: String::new(),
        }
    }

    pub fn version() -> Self {
        let summary = format!("keela {}", env!("CARGO_PKG_VERSION"));

        Self { summary, ..Self::new("version") }
    }

    pub fn fail(&mut self, file: &Path, code: Code, message: String) {
        self.failures.push(Failure { file: file.display().to_string(), code, message });
    }

    /// Says why something ended that has no place in the source.
    pub fn stop(&mut self, why: String) {
        self.stopped = Some(why);
    }

    pub fn is_good(&self) -> bool {
        self.mistakes.is_empty()
            && self.failures.is_empty()
            && self.stopped.is_none()
            && !self.unformatted
            && !self.differs
            && self.requirements.iter().all(|requirement| requirement.failure.is_none())
    }

    /// 0 when all is well, 1 for mistakes in the source, and 3 when a file cannot be read or
    /// written, or nobody agreed to what a program asks for. 2 is for a command that was called wrongly, and 4
    /// for a plan with a difference that somebody asked about.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            _ if !self.failures.is_empty() || self.stopped.is_some() => ExitCode::from(3),
            _ if self.differs => ExitCode::from(4),
            _ if !self.is_good() => ExitCode::from(1),
            _ => ExitCode::SUCCESS,
        }
    }

    /// What was found, for people, in groups with space between them.
    pub fn result(&self) -> String {
        let mut all: Vec<_> = self.mistakes.iter().map(Mistake::text).collect();

        let requirements =
            self.requirements.iter().map(|Requirement { name, failure }| match failure {
                None => Branch::new(look::done(name)),
                Some(why) => Branch::with(
                    format!("{RED}✗ {name}{RED:#}"),
                    [agree::sentence(&printable(why))],
                ),
            });

        all.push(look::listing("Requirements", &requirements.collect::<Vec<_>>()));

        // Whoever agreed to the plan at a terminal has read it there.
        if !self.planned.as_ref().is_some_and(|worked| worked.is_shown) {
            all.push(left_out(&self.omitted));
        }

        let targets = self.targets.iter().flatten().map(plugin);

        all.push(look::listing("Target Plugins", &targets.collect::<Vec<_>>()));

        // Somebody who installs one without a question hears of it here.
        if let (Some([new]), Some(old)) = (self.targets.as_deref(), &self.replaced) {
            let more = agree::run_otherwise(&new.description, &old.description);
            let more: Vec<_> = more.iter().map(|change| printable(change)).collect();

            all.push(more.join("\n"));
        }

        let imported = self.imported.iter().flatten().map(import::shown);

        all.push(look::listing("Imported Code", &imported.collect::<Vec<_>>()));

        let secrets = self.secrets.iter().flatten().map(|Stored { name, address }| {
            Branch::with(format!("{BOLD}{name}{BOLD:#}"), [printable(address)])
        });

        all.push(look::listing("Secrets", &secrets.collect::<Vec<_>>()));

        let folders = self.folders.iter().flatten().map(|Moved { folder, path }| {
            Branch::with(format!("{BOLD}{}{BOLD:#}", printable(folder)), [printable(path)])
        });

        all.push(look::listing("Folders", &folders.collect::<Vec<_>>()));

        if let Some(Exported { left, review, is_seen, .. }) = &self.exported {
            let left = left.iter().map(|Left { what, why }| {
                Branch::with(printable(what), [agree::sentence(&printable(why))])
            });

            all.push(look::listing("Left Out", &left.collect::<Vec<_>>()));

            if self.stopped.is_some() && !is_seen {
                let review: Vec<_> = export::lines(review).into_iter().map(Branch::new).collect();

                all.push(look::listing("Text That Looks Like A Secret", &review));
            }
        }

        let recovered = self.recovered.as_ref().map(|recovered| match recovered {
            Recovered::Finished => {
                "An earlier change had ended before it was done, and is complete now."
            }

            Recovered::Restored(_) => {
                "An earlier change had ended in the middle, so its files were put back first."
            }
        });

        all.extend(recovered.map(str::to_owned));

        if let Some(worked) = &self.planned {
            all.push(plan::text(worked));

            // Whoever said no, or could not go on, has nothing to do yet.
            if self.stopped.is_none() {
                all.push(plan::commands(worked));
            }
        }

        let files = self.files.iter().flat_map(|made| &made.files);

        let files = files.map(|GeneratedFile { path, shared, .. }| {
            let note = if *shared { ", shared" } else { "" };

            Branch::new(format!("{}{DIM}{note}{DIM:#}", printable(path)))
        });

        all.push(look::listing("Files", &files.collect::<Vec<_>>()));

        let changed = self.changed.iter();
        let changed = changed.map(|file| Branch::new(printable(&file.display().to_string())));
        let head = if self.unformatted { "Not Formatted" } else { "Formatted" };

        all.push(look::listing(head, &changed.collect::<Vec<_>>()));

        if let Some(first) = self.mistakes.first() {
            let code = first.diagnostic.code;
            let page = format!("Read about {} on {}", code.text(), code.explanation());

            // What stops a program is often no mistake in its source, such as a file that is gone.
            all.push(if self.has_run {
                page
            } else {
                format!("{}. {page}", count(self.mistakes.len(), "mistake"))
            });
        }

        if self.is_cut {
            all.push(format!("No more than {MAX_ERRORS} are shown for a program or file."));
        }

        let advice = self.planned.as_ref().map(plan::advice_of).unwrap_or_default();

        all.push(look::code(&[&*self.summary, &*advice].map(str::trim_end).join("\n")));

        look::groups(all)
    }

    /// What kept the command from its work, for people.
    pub fn failures(&self) -> String {
        let mut text = String::new();

        for Failure { code, message, file, .. } in &self.failures {
            let message = printable(message);

            // The name of a file stays as it is, also at the beginning of a sentence.
            let message =
                if message.starts_with(&*printable(file)) { message } else { begun(&message) };

            let _ = writeln!(text, "{BOLD}{message}.{BOLD:#} {RED}[{}]{RED:#}", code.text());
        }

        if let Some(why) = &self.stopped {
            let _ = writeln!(text, "{BOLD}{}.{BOLD:#}", begun(&printable(why)));
        }

        text
    }

    pub fn json(&self) -> String {
        let mistakes = self.mistakes.iter().map(|mistake| JsonError {
            code: mistake.diagnostic.code.text(),
            message: &mistake.diagnostic.message,
            help: mistake.diagnostic.help.as_deref(),
            file: &mistake.file,
            start: Some(mistake.start.into()),
            end: Some(mistake.end.into()),
            explanation: mistake.diagnostic.code.explanation(),
        });

        let failures = self.failures.iter().map(|failure| JsonError {
            code: failure.code.text(),
            message: &failure.message,
            help: None,
            file: &failure.file,
            start: None,
            end: None,
            explanation: failure.code.explanation(),
        });

        let changed = self.changed.iter().map(|file| file.display().to_string()).collect();

        let requirements = self.requirements.iter().map(|requirement| JsonRequirement {
            name: requirement.name,
            met: requirement.failure.is_none(),
            failure: requirement.failure.as_deref(),
        });

        let requirements = requirements.collect();

        let omitted = self.omitted.iter().map(|left| JsonOmission {
            target: &left.target,
            what: &left.what,
            file: &left.file,
            start: left.start.into(),
        });

        let targets = self.targets.as_ref();

        // Each of them changes on its own.
        let is_version = self.command == "version";

        let json = Json {
            version: VERSION,
            command: self.command,
            ok: self.is_good(),
            complete: self.is_complete && self.failures.is_empty() && self.stopped.is_none(),
            errors: mistakes.chain(failures).collect(),
            changed: (self.command == "fmt").then_some(changed),
            stopped: self.stopped.as_deref(),
            keela: is_version.then_some(env!("CARGO_PKG_VERSION")),
            language: is_version.then_some(EDITION),
            protocol: is_version.then_some(PROTOCOL),
            state: is_version.then_some(STATE),
            built: self.built.as_ref(),
            generated: self.files.as_ref(),
            recovered: self.recovered.as_ref().map(|recovered| match recovered {
                Recovered::Finished => "completed",
                Recovered::Restored(_) => "restored",
            }),
            planned: self.planned.as_ref().map(JsonPlan::from),
            exported: self.exported.as_ref().map(JsonExported::from),
            explained: self.explained.as_ref(),
            requirements,
            omitted: omitted.collect(),
            targets: targets.map(|targets| targets.iter().map(JsonTarget::from).collect()),
            available: self.available.as_deref(),
            updates: self.updates.as_deref(),
            replaced: self.replaced.as_ref().map(JsonTarget::from),
            imported: self.imported.as_deref(),
            secrets: self.secrets.as_deref(),
            folders: self.folders.as_deref(),
        };

        serde_json::to_string(&json).expect("a report has only text and numbers")
    }
}

/// A number with its noun, as in `3 files`.
pub fn count(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}
