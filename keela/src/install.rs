//! The programs that a setup wants with `version`: what a plan says about them, and how they come and go.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write as _};
use std::path::Path;

use keela_host::{
    Action, Found, InstalledProgram, Installing, Installs, Planned, Reach, Returning, Web,
    printable,
};

use keela_target::{Description, compare};
use serde::{Deserialize, Serialize};

use crate::look::{Branch, DIM};
use crate::plan::{Placed, WARN, Wish, mark, strange_folders};
use crate::report::count;
use crate::take;

/// Something that happens with the program of a target.
pub enum Step {
    Install(Box<Installing>),
    /// No setup wants it any more.
    Remove {
        target: String,
        program: InstalledProgram,
        returning: Returning,
        /// Why nobody knows whether it runs.
        unsure: Option<String>,
    },
    /// It is there as the setup wants it. Only the note about it changes, when Keela installed it.
    Join {
        target: String,
        title: String,
        found: Found,
    },
    /// It has another version than the setup wants, and goes to that one only by itself.
    Behind {
        target: String,
        title: String,
        found: Found,
        wanted: String,
        /// The command that somebody can run.
        command: String,
    },
    /// Another setup still wants it. Only the note about it changes.
    Leave(String),
}

/// A step in a saved plan, by everything that somebody saw of it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInstall {
    pub target: String,
    /// The version that comes, or nothing when it goes away.
    pub version: Option<String>,
    sha256: Option<String>,
    /// Where the program was before, and its version.
    before: Option<(String, Option<String>)>,
    moved: Vec<String>,
}

/// Finds out which programs have to come and which have to go. `versions` has the targets of the setup, with the version
/// that each has to have.
pub fn work_out(
    place: &Placed,
    targets: &[&Description],
    versions: &BTreeMap<String, String>,
    wish: &Wish,
) -> Result<Vec<Step>, String> {
    let Some(installs) = &place.installs else {
        return match targets.iter().find(|target| versions.contains_key(&target.name)) {
            None => Ok(Vec::new()),

            Some(Description { title, .. }) => Err(format!(
                "`version` installs {title} for all of your projects, so it only works with `--home`. Add that, or take \
                 `version` out of the setup"
            )),
        };
    };

    let mut steps = Vec::new();

    if !wish.is_files_only {
        let strange = strange_folders(place);
        let reach = reach();

        for target in targets {
            let Some(version) = versions.get(&target.name) else { continue };

            let fixed = wish.versions.get(&target.name).map(String::as_str);

            let planned =
                installs.plan(target, version, fixed, &place.source, &strange, &*reach)?;

            steps.push(match planned {
                Planned::Comes(installing) => Step::Install(installing),

                Planned::Right(found) => {
                    Step::Join { target: target.name.clone(), title: target.title.clone(), found }
                }

                Planned::Moves { found, wanted, words } => {
                    let program = target.install.iter().map(|install| &*install.program);
                    let words = program.chain(words.iter().map(String::as_str));

                    Step::Behind {
                        target: target.name.clone(),
                        title: target.title.clone(),
                        found,
                        wanted,
                        command: words.collect::<Vec<_>>().join(" "),
                    }
                }
            });
        }
    }

    if !wish.is_files_only {
        steps.extend(gone(place, targets, wish)?);
    }

    Ok(steps)
}

/// The programs that a setup has from Keela for targets that it does not name any more. It fails when one of them runs,
/// because that one would go on without its files, and never start again.
pub fn gone(place: &Placed, targets: &[&Description], wish: &Wish) -> Result<Vec<Step>, String> {
    let Some(installs) = &place.installs else { return Ok(Vec::new()) };

    let strange = strange_folders(place);

    let is_gone = |target: &str| {
        wish.target.as_deref().is_none_or(|only| only == target)
            && targets.iter().all(|one| one.name != target)
    };

    installs
        .of(&place.source)
        .filter(|(target, _)| is_gone(target))
        .map(|(target, program)| match program.setups.len() {
            1 => {
                let unsure = match take::runs(target, &program.homes, installs, &strange) {
                    Ok(true) => return Err(it_runs(program)),
                    Ok(false) => None,
                    Err(why) => Some(why),
                };

                Ok(Step::Remove {
                    target: target.to_owned(),
                    returning: installs.returning(target, program),
                    program: program.clone(),
                    unsure,
                })
            }

            _ => Ok(Step::Leave(target.to_owned())),
        })
        .collect()
}

fn it_runs(program: &InstalledProgram) -> String {
    format!(
        "{} runs, and its program would go away. Stop it first, as the page about it in the handbook says",
        printable(&program.title)
    )
}

/// Looks once more right before the change, because somebody can have started one since the plan was made.
pub fn check_that_none_runs(place: &Placed, steps: &[Step]) -> Result<(), String> {
    let Some(installs) = &place.installs else { return Ok(()) };

    for step in steps {
        let Step::Remove { target, program, unsure, .. } = step else { continue };

        match take::runs(target, &program.homes, installs, &strange_folders(place)) {
            Ok(false) => {}
            Ok(true) => return Err(it_runs(program)),

            // Whoever agreed has read that already.
            Err(_) if unsure.is_some() => {}

            Err(why) => {
                return Err(format!(
                    "Keela cannot see any more whether {} runs, so it was not removed: {why}",
                    printable(&program.title)
                ));
            }
        }
    }

    Ok(())
}

impl Step {
    /// The target of a program that comes or is there, with what people call it.
    pub fn title_mut(&mut self) -> Option<(&str, &mut String)> {
        match self {
            Self::Install(one) => Some((&one.target, &mut one.title)),

            Self::Join { target, title, .. } | Self::Behind { target, title, .. } => {
                Some((target, title))
            }

            Self::Remove { .. } | Self::Leave(_) => None,
        }
    }

    pub fn is_change(&self) -> bool {
        matches!(self, Self::Install(_) | Self::Remove { .. })
    }

    /// Whether somebody has to do something so that the version is right.
    pub fn is_behind(&self) -> bool {
        matches!(self, Self::Behind { .. })
    }

    pub fn installing(&self) -> Option<&Installing> {
        match self {
            Self::Install(installing) => Some(installing),
            _ => None,
        }
    }

    pub fn saved(&self) -> Option<SavedInstall> {
        match self {
            Self::Install(installing) => {
                let Installing { target, version, sha256, before, moved, .. } = &**installing;

                Some(SavedInstall {
                    target: target.clone(),
                    version: Some(version.clone()),
                    sha256: Some(sha256.clone()),

                    before: before
                        .as_ref()
                        .map(|found| (found.path.display().to_string(), found.version.clone())),

                    moved: moved.iter().map(|path| path.display().to_string()).collect(),
                })
            }

            Self::Remove { target, program, .. } => Some(SavedInstall {
                target: target.clone(),
                version: None,
                sha256: None,
                before: Some((String::new(), Some(program.version.clone()))),
                moved: Vec::new(),
            }),

            Self::Join { .. } | Self::Behind { .. } | Self::Leave(_) => None,
        }
    }

    /// What happens, in one line.
    pub fn line(&self) -> Option<String> {
        match self {
            Self::Install(installing) => {
                let Installing { title, version, is_latest, before, at, .. } = &**installing;

                let latest = if *is_latest { ", the latest," } else { "" };

                let before = match before.as_ref().map(|found| found.version.as_deref()) {
                    None => String::new(),
                    Some(None) => ", in the place of one that says no version".to_owned(),

                    Some(Some(here)) if here == version => {
                        " again, because one of its commands is gone".to_owned()
                    }

                    Some(Some(here)) => format!(", in the place of {here}"),
                };

                Some(format!(
                    "install {} {version}{latest} as {}{before}",
                    printable(title),
                    printable(&at.display().to_string())
                ))
            }

            Self::Remove { program, .. } => Some(format!(
                "remove {} {}, which Keela installed",
                printable(&program.title),
                program.version
            )),

            Self::Join { .. } | Self::Behind { .. } | Self::Leave(_) => None,
        }
    }

    fn action(&self) -> Action {
        match self {
            Self::Install(installing) if installing.before.is_some() => Action::Change,
            Self::Remove { .. } => Action::Remove,
            _ => Action::Add,
        }
    }

    /// The same for people, with everything that they have to know before they agree.
    pub fn branch(&self) -> Option<Branch> {
        // It can be another one tomorrow, and only whoever installed it knows how.
        if let Self::Join { title, found, .. } = self
            && !found.is_ours
        {
            return Some(Branch::with(
                format!("{} at {}", printable(title), printable(&found.path.display().to_string())),
                ["It has the version that this setup wants. Keela did not install it, so it stays as it is".to_owned()],
            ));
        }

        if let Self::Behind { title, found, wanted, command, .. } = self {
            let title = printable(title);
            let at = printable(&found.path.display().to_string());
            let begin = format!("{WARN}Warning{WARN:#}: {title}");
            let itself = format!("{title} changes its version itself, so Keela leaves it");

            let text = match &found.version {
                None => format!(
                    "{begin} is at {at}, and does not say its version. This setup wants {wanted}. {itself}. Find out what is \
                     wrong with it"
                ),

                // Most programs refuse to go back, because what they wrote is newer.
                Some(here) if compare(here, wanted).is_gt() => format!(
                    "{begin} {here} is at {at}, and this setup wants {wanted}, which is older. {itself}. Write the version that \
                     is here"
                ),

                Some(here) => format!(
                    "{begin} {here} is at {at}, and this setup wants {wanted}. {itself}. Run `{command}`, or write the version \
                     that is here"
                ),
            };

            return Some(Branch::new(text));
        }

        let line = self.line()?;
        let (mark, style) = mark(self.action());

        let more = match self {
            Self::Install(installing) => more(installing),

            Self::Remove { returning, unsure, program, .. } => {
                let shown = |path: &Path| printable(&path.display().to_string());

                let unsure = unsure.as_ref().map(|why| {
                    format!(
                        "Keela cannot see whether {} runs: {}. Stop it first if it does",
                        printable(&program.title),
                        printable(why)
                    )
                });

                let back = returning
                    .back
                    .iter()
                    .map(|(path, _)| format!("{} comes back, as it was before", shown(path)));

                let left = returning.left.iter().map(|path| {
                    format!(
                        "An older one of yours stays at {}, because its name is taken",
                        shown(path)
                    )
                });

                unsure.into_iter().chain(back).chain(left).collect()
            }

            Self::Join { .. } | Self::Behind { .. } | Self::Leave(_) => Vec::new(),
        };

        Some(Branch::with(format!("{style}{mark}{style:#} {line}"), more))
    }
}

/// What there is to know about a program before it comes.
fn more(installing: &Installing) -> Vec<String> {
    let Installing { target, title, commands, host, node, before, moved, others, .. } = installing;
    let commands: Vec<_> = commands.iter().map(|command| format!("`{command}`")).collect();

    let mut all = vec![format!(
        "{DIM}From {host}, with the SHA-256 that its release names. You call it with {}{DIM:#}",
        commands.join(" and ")
    )];

    if let Some(node) = node {
        let node = printable(&node.display().to_string());

        all.push(format!("{DIM}It runs with Node.js, which is {node} here{DIM:#}"));
    }

    let mut warnings = Vec::new();

    if installing.may_go_back {
        warnings.push(format!(
            "{title} changes its version itself, and the one that was here is gone. If it was newer than {}, write that \
             version, because an older one can fail with what a newer one wrote.",
            installing.version
        ));
    }

    for path in moved {
        warnings.push(format!(
            "{} is there already, and Keela did not install it. It moves aside, and `keela remove` brings it back.",
            printable(&path.display().to_string())
        ));
    }

    let other = before.as_ref().filter(|found| !found.is_ours && !moved.contains(&found.path));

    if let Some(found) = other {
        warnings.push(format!(
            "Keela did not install {}. That one stays, but {} comes first in `PATH`, so its name means the new one \
             from then on.",
            printable(&found.path.display().to_string()),
            printable(&installing.at.parent().unwrap_or(&installing.at).display().to_string())
        ));
    }

    if !others.is_empty() {
        let others: Vec<_> = others.iter().map(|source| printable(source)).collect();

        warnings.push(format!("{title} changes for {}, too.", others.join(" and ")));
    }

    all.extend(
        warnings
            .iter()
            .map(|warning| format!("{WARN}Warning{WARN:#}: {}", warning.trim_end_matches('.'))),
    );

    if installing.takes_over() {
        all.push(format!("{DIM}A script needs `--replace {target}` for that{DIM:#}"));
    }

    all
}

/// What somebody has to do so that a program can be called by its name.
pub fn advice(steps: &[Step], installs: Option<&Installs>) -> Option<String> {
    let is_missing =
        steps.iter().filter_map(Step::installing).any(|installing| !installing.is_on_path);

    let folder = installs.filter(|_| is_missing)?.commands();
    let folder = printable(&folder.display().to_string());

    Some(if cfg!(windows) {
        format!(
            "{folder} is not in `PATH`. Add it in the settings of Windows, and open a new terminal."
        )
    } else {
        format!(
            "{folder} is not in `PATH`, so your shell does not find what is in it. Add this line to the file that your \
             shell reads: export PATH=\"$HOME/.local/bin:$PATH\""
        )
    })
}

/// How many programs come and go, or did.
pub fn summary(steps: &[Step], is_done: bool) -> Option<String> {
    let new = steps.iter().filter(|step| step.installing().is_some()).count();

    let old = steps.iter().filter(|step| matches!(step, Step::Remove { .. })).count();

    let part = |number: usize, to: &str, done: &str| {
        (number > 0)
            .then(|| format!("{} {}.", count(number, "program"), if is_done { done } else { to }))
    };

    let parts = [part(new, "to install", "installed"), part(old, "to remove", "removed")];
    let parts: Vec<_> = parts.into_iter().flatten().collect();

    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Puts all programs in their places, or none when one of them does not arrive as it should.
pub fn put(place: &mut Placed, steps: &[Step]) -> Result<(), String> {
    let strange = strange_folders(place);
    let Some(installs) = &mut place.installs else { return Ok(()) };

    let reach = reach();
    let mut ready = Vec::new();

    for installing in steps.iter().filter_map(Step::installing) {
        let mut progress = Progress::new(installing);

        let one = installs.prepare(installing, &strange, &*reach, &mut |done, all| {
            progress.show(done, all);
        });

        progress.end();

        ready.push(one.map_err(|why| {
            format!("{why}. Nothing was changed, no settings either. Run `keela apply` again")
        })?);
    }

    for one in &ready {
        installs.put(one, &place.source)?;
    }

    for step in steps {
        if let Step::Join { target, .. } | Step::Behind { target, .. } = step {
            installs.join(target, &place.source)?;
        }
    }

    Ok(())
}

/// Takes the programs away that no setup wants any more.
pub fn release(place: &mut Placed, steps: &[Step]) -> Result<(), String> {
    let Some(installs) = &mut place.installs else { return Ok(()) };

    for step in steps {
        if let Step::Remove { target, .. } | Step::Leave(target) = step {
            installs.release(target, &place.source)?;
        }
    }

    Ok(())
}

/// Says how far a download is, because a large one takes minutes.
struct Progress<'a> {
    of: &'a Installing,
    is_terminal: bool,
    /// The last number of MB, so that not every piece writes a line.
    shown: Option<u64>,
}

impl<'a> Progress<'a> {
    fn new(of: &'a Installing) -> Self {
        let is_terminal = io::stderr().is_terminal();

        if !is_terminal {
            let _ = writeln!(io::stderr(), "Downloading {} {}", printable(&of.title), of.version);
        }

        Self { of, is_terminal, shown: None }
    }

    fn show(&mut self, done: u64, all: Option<u64>) {
        const MB: u64 = 1_000_000;

        if !self.is_terminal || self.shown == Some(done / MB) {
            return;
        }

        self.shown = Some(done / MB);

        let Installing { title, version, .. } = self.of;
        let all = all.map(|all| format!(" of {}", all.div_ceil(MB))).unwrap_or_default();

        let _ = write!(
            io::stderr(),
            "\r\x1b[KDownloading {} {version}: {}{all} MB",
            printable(title),
            done / MB
        );
    }

    /// Leaves the line to what comes next.
    fn end(&self) {
        if self.shown.is_some() {
            let _ = write!(io::stderr(), "\r\x1b[K");
        }
    }
}

fn reach() -> Box<dyn Reach> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("KEELA_TEST_HOSTS") {
        return Box::new(made_up::Hosts(folder.into()));
    }

    Box::new(Web)
}

/// Hosts that are folders, for the tests of the whole program. No Keela that people get has them.
#[cfg(debug_assertions)]
mod made_up {
    use std::fs::File;
    use std::path::PathBuf;
    use std::time::Duration;

    use keela_host::{Answer, Reach};

    pub struct Hosts(pub PathBuf);

    impl Reach for Hosts {
        fn get(&self, address: &str, _most: Duration) -> Result<Answer, String> {
            let path = address.strip_prefix("https://").ok_or("a made-up host is encrypted")?;

            if !self.0.exists() {
                return Err("nobody answers".to_owned());
            }

            Ok(match File::open(self.0.join(path)) {
                Ok(file) => Answer {
                    status: 200,
                    leads_to: None,
                    length: file.metadata().ok().map(|found| found.len()),
                    body: Box::new(file),
                },

                Err(_) => Answer {
                    status: 404,
                    leads_to: None,
                    length: None,
                    body: Box::new(std::io::empty()),
                },
            })
        }
    }
}
