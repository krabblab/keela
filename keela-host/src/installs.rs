//! Puts the program of a target on this computer, and takes it away again.
//!
//! Each program has a folder of its own that belongs to Keela, and the folder for the commands of the user has only a
//! link to it. So an older program stays whole until the new one is there, and nothing of somebody else is lost: what
//! has the name already moves aside, and comes back when Keela takes its own away.

use std::collections::{BTreeMap, BTreeSet};
use std::env::consts::EXE_SUFFIX;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use keela_target::{
    Build, Description, Install, LATEST, Needs, Processor, Program, System, VERSION, compare,
    is_name, is_version, version_in,
};

use serde::{Deserialize, Serialize};

use crate::archives::open_into;
use crate::calls::{Call, folders_of_programs};
use crate::downloads::{Downloads, build_for, with};
use crate::files::cause;
use crate::folders::{self, Temporary};
use crate::ownership::Ownership;
use crate::permissions::{names_of, program_folders, search};
use crate::requests::Reach;
use crate::stop::printable;
use crate::targets::{read_up_to, write_whole};
use crate::trust;

/// The version of the note about all programs.
const NOTE: u32 = 1;

const MOST_BYTES: u64 = 4_000_000;
const MOST_WAITING: Duration = Duration::from_secs(10);

/// How long a program can take to say its version. A large one is slow the first time.
const PATIENCE: Duration = Duration::from_secs(30);

/// What people call Node.js.
const NODE: &str = "node";

/// How a script on Windows finds Node.js. By its name alone, the one of a project somebody is in would come first, and a
/// project could run a program of its own that way.
///
/// It looks from the folder of the script, because an empty part of `PATH`, or one like `.`, means the folder somebody is in.
#[cfg(not(unix))]
const FIND_NODE: &str = "@setlocal DisableDelayedExpansion\r\n\
    @set \"KEELA_NODE=\"\r\n\
    @pushd \"%~dp0\"\r\n\
    @for %%I in (node.exe node.com node.cmd node.bat) do @if not defined KEELA_NODE set \"KEELA_NODE=%%~$PATH:I\"\r\n\
    @popd\r\n\
    @if not defined KEELA_NODE (echo There is no Node.js in the folders of PATH. Install it first.>&2& exit /b 1)\r\n";

#[cfg(not(unix))]
const CALL_NODE: &str = "\"%KEELA_NODE%\" ";

/// The folder beside the commands for what had one of their names before. It is on the same disk, so moving is one step.
const ASIDE: &str = ".keela";

/// How many folders one version can have, and how many programs can be set aside with one name.
const MOST_NAMES: usize = 1_000;

/// Hears how many bytes of a download are here, and of how many.
pub type WentOn<'a> = dyn FnMut(u64, Option<u64>) + 'a;

/// The programs that this user has from Keela. No other Keela changes them until this is dropped.
#[derive(Debug)]
pub struct Installs {
    /// Where the programs are.
    folder: PathBuf,
    /// Where people call them.
    commands: PathBuf,
    path: PathBuf,
    notes: Notes,
    _lock: File,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notes {
    version: u32,
    /// By the names of their targets.
    programs: BTreeMap<String, InstalledProgram>,
}

/// A program that Keela installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledProgram {
    pub title: String,
    pub version: String,
    /// Its folder, with everything that came with it.
    folder: PathBuf,
    /// Each command, with the program that it runs.
    commands: BTreeMap<String, PathBuf>,
    /// What was there before, and where it is now. The last one was there most recently.
    aside: BTreeMap<PathBuf, Vec<PathBuf>>,
    /// The setups that want it, by their whole paths. It stays until none does.
    pub setups: BTreeSet<String>,
    /// The folders that setups named for its settings. It can run once for each.
    pub homes: BTreeSet<PathBuf>,
}

/// What becomes of the programs that moved aside, once the one of Keela is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Returning {
    /// Where each comes back, and where it is until then.
    pub back: Vec<(PathBuf, PathBuf)>,
    /// Those whose name another one has. They stay where they are.
    pub left: Vec<PathBuf>,
}

/// The program of a target as it is here now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    /// Nothing when it does not say one.
    pub version: Option<String>,
    /// Whether Keela installed it.
    pub is_ours: bool,
}

/// What a setup that wants a version of a program needs.
pub enum Planned {
    /// This one is right, whoever installed it.
    Right(Found),
    Comes(Box<Installing>),
    /// This one is here, and goes to the version that is wanted only by itself, with the words after its name.
    Moves {
        found: Found,
        wanted: String,
        words: Vec<String>,
    },
}

/// A program that has to come.
#[derive(Debug, Clone)]
pub struct Installing {
    pub target: String,
    pub title: String,
    /// What people can call then.
    pub commands: Vec<String>,
    pub version: String,
    /// Whether the setup wants the newest one, whichever that is.
    pub is_latest: bool,
    pub sha256: String,
    /// The host that has it.
    pub host: String,
    /// Where the program will be called.
    pub at: PathBuf,
    /// The Node.js that it runs with, when it needs one.
    pub node: Option<PathBuf>,
    /// The one that counts until then.
    pub before: Option<Found>,
    /// What else has one of the names, and moves aside.
    pub moved: Vec<PathBuf>,
    /// The other setups that have the program from Keela, too.
    pub others: BTreeSet<String>,
    /// Whether a newer one could have been here, which nobody can ask any more.
    pub may_go_back: bool,
    /// Whether people can call it without its folder.
    pub is_on_path: bool,
    install: Install,
    build: Build,
}

impl Installing {
    /// Whether something of somebody else would no longer be what its name means.
    pub fn takes_over(&self) -> bool {
        !self.moved.is_empty() || self.before.as_ref().is_some_and(|before| !before.is_ours)
    }
}

/// A program that is downloaded, checked, and says the right version. It goes away again unless it is put in its place.
pub struct Ready<'a> {
    of: &'a Installing,
    folder: Temporary,
}

impl Installs {
    /// Opens what Keela knows about the programs of this user.
    ///
    /// # Errors
    ///
    /// Fails when that cannot be read, or another Keela changes it.
    pub fn open() -> Result<Self, String> {
        let homeless = "nothing says where your home folder is. Set `HOME`";
        let home = folders::home().ok_or(homeless)?;
        let state = Ownership::usual().ok_or(homeless)?;
        let folder = folders::data().ok_or(homeless)?.join("programs");
        let commands = home.join(".local").join("bin");
        let path = state.join("programs.json");
        let failed = |error: io::Error| format!("cannot use {}: {}", path.display(), cause(&error));

        folders::make_private(&state).map_err(failed)?;

        if !folders::is_private(&state) {
            return Err(format!(
                "{} has to belong to you, and nobody else may open it. Close it with `chmod 700`",
                state.display()
            ));
        }

        let lock = folders::lock(&path.with_extension("lock"), MOST_WAITING)
            .map_err(failed)?
            .ok_or("another Keela installs programs right now. Try again once it is done")?;

        let notes = match read_up_to(&path, MOST_BYTES) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Notes { version: NOTE, programs: BTreeMap::new() }
            }

            Err(error) => return Err(failed(error)),

            Ok(text) => text
                .and_then(|text| serde_json::from_slice::<Notes>(&text).ok())
                .filter(|notes| notes.version == NOTE && notes.is_inside(&folder, &commands))
                .ok_or_else(|| {
                    format!(
                        "{} is damaged or of another Keela, so nobody knows which programs this one installed. Move it \
                         away, and Keela installs again what a setup wants. Programs that were there \
                         before Keela are in {}",
                        path.display(),
                        commands.join(ASIDE).display()
                    )
                })?,
        };

        Ok(Self { folder, commands, path, notes, _lock: lock })
    }

    /// The folder in which people call the programs.
    pub fn commands(&self) -> &Path {
        &self.commands
    }

    /// The programs that a setup has from Keela, with the names of their targets.
    pub fn of<'s>(
        &'s self,
        source: &'s str,
    ) -> impl Iterator<Item = (&'s str, &'s InstalledProgram)> {
        let programs = self.notes.programs.iter();

        programs
            .filter(move |(_, program)| program.setups.contains(source))
            .map(|(target, program)| (&**target, program))
    }

    /// What has to be done so that a target has the version that a setup wants. `fixed` is the number that somebody has
    /// seen already for the newest one.
    ///
    /// Only an exact version that is here already needs no network.
    ///
    /// # Errors
    ///
    /// Fails with the reason for people when it cannot be done.
    pub fn plan(
        &self,
        target: &Description,
        version: &str,
        fixed: Option<&str>,
        source: &str,
        strange: &[PathBuf],
        reach: &dyn Reach,
    ) -> Result<Planned, String> {
        let Description { name, title, install, .. } = target;

        let install =
            install.as_ref().ok_or_else(|| format!("the plugin for {title} installs nothing"))?;

        let downloads = Downloads::new(install, reach);
        let is_latest = version == LATEST;
        let failed = |why: &dyn std::fmt::Display| format!("cannot install {title}: {why}");

        // A file could say anything, and an exact version is only the one of the setup.
        let fixed = fixed.filter(|fixed| is_latest && is_version(fixed));

        let wanted = match fixed {
            Some(fixed) => fixed.to_owned(),
            None if is_latest => downloads.newest().map_err(|error| failed(&error))?,
            None => version.to_owned(),
        };

        let before = self.look(name, install, strange)?;

        let is_right = |found: &Found| {
            let is_whole = if install.updates.is_empty() {
                self.is_whole(name, install)
            } else {
                self.is_there(name, install)
            };

            let is_whole = !found.is_ours || is_whole;

            is_whole
                && found.version.as_deref().is_some_and(|here| {
                    here == wanted || (is_latest && compare(here, &wanted).is_gt())
                })
        };

        if let Some(found) = before.as_ref().filter(|found| is_right(found)) {
            return Ok(Planned::Right(found.clone()));
        }

        // It cannot do anything itself when it is broken. Going back is still up to a person.
        let is_broken = |found: &Found| {
            found.is_ours
                && !self.is_there(name, install)
                && found.version.as_ref().is_some_and(|here| !compare(here, &wanted).is_gt())
        };

        let itself = before.as_ref().filter(|_| !install.updates.is_empty());

        if let Some(found) = itself.filter(|found| !is_broken(found)) {
            let words = install.updates.iter().map(|word| word.replace(VERSION, &wanted));

            return Ok(Planned::Moves { found: found.clone(), words: words.collect(), wanted });
        }

        let is_on_path = self.is_first(before.as_ref()).map_err(|other| {
            failed(&format!(
                "{} comes first in the folders of `PATH`, so `{}` would still mean that one. Put {} before it, or remove \
                 that one",
                other.display(),
                install.program,
                self.commands.display()
            ))
        })?;

        let build = here(install).ok_or_else(|| {
            failed(&format!(
                "it has no release for this computer ({} on {}), as far as its plugin knows. Install it yourself, and \
                 take `version` out of the setup",
                std::env::consts::OS,
                std::env::consts::ARCH
            ))
        })?;

        let node = node_for(install, strange).map_err(|why| failed(&why))?;

        let sha256 = downloads.sha256(&wanted, build).map_err(|error| failed(&error))?;

        let moved = install.commands.iter().flat_map(|command| self.strangers(name, &command.name));

        // Only the program knows how far it went by itself.
        let may_go_back = !install.updates.is_empty()
            && before.is_none()
            && self.notes.programs.contains_key(name);

        let others = self.notes.programs.get(name).map(|program| program.setups.clone());
        let mut others = others.unwrap_or_default();

        others.remove(source);

        Ok(Planned::Comes(Box::new(Installing {
            target: name.clone(),
            title: title.clone(),
            commands: install.commands.iter().map(|command| command.name.clone()).collect(),
            version: wanted,
            is_latest,
            sha256,
            host: Downloads::host_of(build).to_owned(),
            at: self.at(&install.program),
            node,
            before,
            moved: moved.collect(),
            others,
            may_go_back,
            is_on_path,
            build: build.clone(),
            install: install.clone(),
        })))
    }

    /// Downloads a program, checks and opens it, and asks it for its version. Nothing that is in use changes.
    ///
    /// # Errors
    ///
    /// Fails with the reason for people. Nothing of it stays then.
    pub fn prepare<'a>(
        &self,
        installing: &'a Installing,
        strange: &[PathBuf],
        reach: &dyn Reach,
        went_on: &mut WentOn<'_>,
    ) -> Result<Ready<'a>, String> {
        let Installing { target, title, version, sha256, install, build, .. } = installing;

        let failed = |why: &dyn std::fmt::Display| {
            format!(
                "{title} {version} was not installed: {}",
                why.to_string().trim_end_matches('.')
            )
        };

        let kept = |error: io::Error| failed(&format!("cannot keep it: {}", cause(&error)));

        let around = self.folder.join(target);

        folders::make_private(&around).map_err(kept)?;

        let folder = Temporary::new_in(&around, "new").map_err(kept)?;
        let whole = folder.path().join("whole");

        fs::create_dir(&whole).map_err(kept)?;

        // An archive is no program, and a program is there right away.
        let path = match &build.packed {
            Some(_) => folder.path().join("download"),
            None => whole.join(file_in(install, &install.commands[0])),
        };

        let mut file = File::create_new(&path).map_err(kept)?;

        Downloads::new(install, reach)
            .fetch(version, build, sha256, &mut file, went_on)
            .map_err(|error| failed(&error))?;

        // A program that somebody writes to does not start.
        drop(file);

        if let Some(packed) = &build.packed {
            let inside = packed.folder.as_deref().map(|folder| with(folder, version));
            let archive = File::open(&path).map_err(kept)?;

            open_into(&archive, packed.r#as, inside.as_deref(), &whole)
                .map_err(|error| failed(&error))?;
        }

        for command in &install.commands {
            let path = whole.join(file_in(install, command));

            if !path.symlink_metadata().is_ok_and(|found| found.is_file()) {
                return Err(failed(&format!(
                    "there is no `{}` in it, as its plugin expects. A newer plugin can help",
                    command.file
                )));
            }

            // Not every archive says that it is a program.
            #[cfg(unix)]
            fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .map_err(kept)?;
        }

        let program = install.commands.iter().find(|command| command.name == install.program);

        let program = program.ok_or_else(|| failed(&"its plugin names no program"))?;
        let program = whole.join(file_in(install, program));

        let says = starts(&program, install, strange)
            .map_err(|why| failed(&format!("it does not start on this computer. {why}")))?;

        if says.as_deref() != Some(version) {
            let says = says.map_or_else(|| "none".to_owned(), |says| printable(&says));

            return Err(failed(&format!(
                "the program that came says another version of itself: {says}"
            )));
        }

        Ok(Ready { of: installing, folder })
    }

    /// Gives a program its place, so that its commands mean this version from now on.
    ///
    /// # Errors
    ///
    /// Fails when something cannot be written. The next time goes on from there.
    pub fn put(&mut self, ready: &Ready<'_>, source: &str) -> Result<(), String> {
        let Installing { target, title, version, install, .. } = ready.of;
        let around = self.folder.join(target);

        let failed = |what: &Path, error: &io::Error| {
            format!("cannot install {title}: cannot write {}: {}", what.display(), cause(error))
        };

        let folder = free(&around, version).map_err(|error| failed(&around, &error))?;

        fs::rename(ready.folder.path().join("whole"), &folder)
            .map_err(|error| failed(&folder, &error))?;

        let before = self.notes.programs.get(target).cloned();

        let (mut aside, mut setups) = (BTreeMap::new(), BTreeSet::new());
        let homes = before.as_ref().map(|before| before.homes.clone()).unwrap_or_default();

        if let Some(before) = &before {
            aside.clone_from(&before.aside);
            setups.clone_from(&before.setups);
        }

        setups.insert(source.to_owned());

        let mut moves = Vec::new();

        for from in install.commands.iter().flat_map(|one| self.strangers(target, &one.name)) {
            let place = self.aside(target);
            let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();

            folders::make_private(&place).map_err(|error| failed(&place, &error))?;

            let to = free(&place, &name).map_err(|error| failed(&place, &error))?;

            let all: &mut Vec<_> = aside.entry(from.clone()).or_default();

            // One that was stopped before it moved is in the note already.
            if !all.contains(&to) {
                all.push(to.clone());
            }

            moves.push((from, to));
        }

        let commands = install
            .commands
            .iter()
            .map(|command| (command.name.clone(), folder.join(file_in(install, command))));

        let program = InstalledProgram {
            title: title.clone(),
            version: version.clone(),
            folder: folder.clone(),
            commands: commands.collect(),
            aside,
            setups,
            homes,
        };

        let gone = before.iter().flat_map(|before| before.commands.keys());

        // Before the note forgets them, or they would stay for good when this ends in the middle.
        for name in gone.filter(|name| !program.commands.contains_key(*name)) {
            self.unlink(target, name).map_err(|error| failed(&self.at(name), &error))?;
        }

        // Before the links, so that nobody takes something of Keela for theirs when this ends in the middle.
        self.notes.programs.insert(target.clone(), program.clone());
        self.write()?;

        fs::create_dir_all(&self.commands).map_err(|error| failed(&self.commands, &error))?;

        for (from, to) in moves {
            fs::rename(&from, to).map_err(|error| failed(&from, &error))?;
        }

        for (name, to) in &program.commands {
            let at = self.at(name);

            link(&at, to, install.needs.is_some()).map_err(|error| failed(&at, &error))?;
        }

        // It can still run, and starts its helpers from there.
        let older = before.map(|before| before.folder);

        remove_others(&around, &[Some(folder), older]);

        Ok(())
    }

    /// Remembers that a setup wants what Keela installed already.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written down.
    pub fn join(&mut self, target: &str, source: &str) -> Result<(), String> {
        let program = self.notes.programs.get_mut(target);

        if program.is_some_and(|program| program.setups.insert(source.to_owned())) {
            self.write()?;
        }

        Ok(())
    }

    /// Notes the folder that a setup names for the settings of a program, whatever becomes of its file.
    ///
    /// # Errors
    ///
    /// Fails when the note cannot be written.
    pub fn lives_in(&mut self, target: &str, home: &Path) -> Result<(), String> {
        let program = self.notes.programs.get_mut(target);

        if program.is_some_and(|program| program.homes.insert(home.to_owned())) {
            self.write()?;
        }

        Ok(())
    }

    /// Takes a program away that no other setup wants. What had its name before comes back.
    ///
    /// # Errors
    ///
    /// Fails when something cannot be removed. The next time goes on from there.
    pub fn release(&mut self, target: &str, source: &str) -> Result<(), String> {
        let Some(program) = self.notes.programs.get_mut(target) else { return Ok(()) };

        program.setups.remove(source);

        if program.setups.is_empty() {
            let program = program.clone();

            let failed = |what: &Path, error: &io::Error| {
                format!("cannot remove {}: {}: {}", program.title, what.display(), cause(error))
            };

            let returning = self.returning(target, &program);

            for name in program.commands.keys() {
                self.unlink(target, name).map_err(|error| failed(&self.at(name), &error))?;
            }

            for (from, to) in &returning.back {
                fs::rename(to, from).map_err(|error| failed(from, &error))?;
            }

            match fs::remove_dir_all(&program.folder) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(&program.folder, &error));
                }

                _ => {}
            }

            // One that was stopped can have left more.
            let _ = fs::remove_dir_all(self.folder.join(target));

            // These stay when something is in them.
            let _ = fs::remove_dir(self.aside(target));
            let _ = fs::remove_dir(self.commands.join(ASIDE));

            self.notes.programs.remove(target);
        }

        self.write()
    }

    /// What becomes of the programs that a program of Keela took the names of.
    pub fn returning(&self, target: &str, program: &InstalledProgram) -> Returning {
        let mut returning = Returning::default();

        for (from, all) in &program.aside {
            let is_ours = program.commands.keys().any(|name| *from == self.at(name))
                && self.is_below(target, from);

            let is_free = is_ours || from.symlink_metadata().is_err();

            let mut there: Vec<_> =
                all.iter().filter(|to| to.symlink_metadata().is_ok()).cloned().collect();

            if is_free && let Some(last) = there.pop() {
                returning.back.push((from.clone(), last));
            }

            returning.left.append(&mut there);
        }

        returning
    }

    /// The program that somebody gets who calls it, or the one of Keela when its folder is not in `PATH`.
    fn look(
        &self,
        target: &str,
        install: &Install,
        strange: &[PathBuf],
    ) -> Result<Option<Found>, String> {
        let at = self.at(&install.program);

        let path = match search(&install.program) {
            Ok(path) => path,
            Err(_) if self.is_ours(target, &install.program) && at.exists() => at.clone(),
            Err(_) => return Ok(None),
        };

        let is_ours = is_same(&path, &at) && self.is_ours(target, &install.program);

        // A script is still a file when its program is gone, and a link is not.
        if is_ours && self.program_of(target, &install.program).is_none() {
            return Ok(None);
        }

        trust::check(&path, strange)?;

        Ok(Some(Found {
            is_ours,
            // One that does not start is no reason to stop. It is what somebody wants to replace.
            version: ask(&path, &install.program, &words_of(install), strange).unwrap_or_default(),
            path,
        }))
    }

    /// Whether each command runs the program that the note names.
    fn is_whole(&self, target: &str, install: &Install) -> bool {
        let program = self.notes.programs.get(target);

        program.is_some_and(|program| {
            install.commands.iter().all(|command| {
                leads_to(&self.at(&command.name)).as_ref() == program.commands.get(&command.name)
            })
        })
    }

    /// Whether a command runs something that Keela installed. When a change was stopped, that is not always the program
    /// that the note names.
    fn is_ours(&self, target: &str, command: &str) -> bool {
        self.is_below(target, &self.at(command))
    }

    /// Whether each command still has a program of Keela. One that updates itself can have another than the note says.
    fn is_there(&self, target: &str, install: &Install) -> bool {
        install.commands.iter().all(|command| self.program_of(target, &command.name).is_some())
    }

    /// The program that Keela installed for a target, whatever else has its name.
    pub fn program_of(&self, target: &str, command: &str) -> Option<PathBuf> {
        let at = self.at(command);

        (self.is_ours(target, command) && leads_to(&at)?.is_file()).then(|| runnable(at))
    }

    fn is_below(&self, target: &str, at: &Path) -> bool {
        leads_to(at).is_some_and(|to| is_inside_of(&to, &self.folder.join(target)))
    }

    /// Where the programs are that had the names of its commands before.
    fn aside(&self, target: &str) -> PathBuf {
        self.commands.join(ASIDE).join(target)
    }

    /// Everything that has the name of a command where Keela puts it, and is of somebody else.
    fn strangers(&self, target: &str, command: &str) -> Vec<PathBuf> {
        let at = self.at(command);

        let is_ours = self.is_ours(target, command);

        names_of(command)
            .map(|name| self.commands.join(name))
            .filter(|path| path.symlink_metadata().is_ok() && !(is_ours && *path == at))
            .collect()
    }

    /// Whether the folder of the commands is in `PATH`, or else the program that would win over one in there.
    fn is_first(&self, before: Option<&Found>) -> Result<bool, PathBuf> {
        let folders = program_folders();

        let ours = folders.iter().position(|folder| is_same_folder(folder, &self.commands));

        let Some(before) = before.filter(|before| !before.is_ours) else {
            return Ok(ours.is_some());
        };

        let theirs = folders.iter().position(|folder| Some(&**folder) == before.path.parent());

        match (ours, theirs) {
            (Some(ours), Some(theirs)) if ours <= theirs => Ok(true),
            _ => Err(before.path.clone()),
        }
    }

    fn at(&self, command: &str) -> PathBuf {
        self.commands.join(file_of(command))
    }

    fn unlink(&self, target: &str, command: &str) -> io::Result<()> {
        // Somebody could have another one there by now.
        if self.is_ours(target, command) { fs::remove_file(self.at(command)) } else { Ok(()) }
    }

    fn write(&self) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(&self.notes).map_err(|error| error.to_string())?;

        write_whole(&self.path, &text, false)
            .map_err(|error| format!("cannot write {}: {}", self.path.display(), cause(&error)))
    }
}

impl Notes {
    /// Whether everything in it is where Keela puts such things. Whatever a note names goes away with its program, so
    /// one that somebody made up must not lead anywhere else.
    fn is_inside(&self, folder: &Path, commands: &Path) -> bool {
        let is_in = |path: &Path, folder: &Path| {
            // One that ends with `..` has a parent and no name.
            path.file_name().is_some() && path.parent() == Some(folder)
        };

        self.programs.iter().all(|(target, program)| {
            let aside = commands.join(ASIDE).join(target);
            let mut names = program.commands.keys();
            let mut moved = program.aside.iter();

            is_name(target)
                && is_in(&program.folder, &folder.join(target))
                && names.all(|name| is_in(&commands.join(name), commands) && !name.contains('/'))
                && moved.all(|(from, all)| {
                    is_in(from, commands) && all.iter().all(|to| is_in(to, &aside))
                })
        })
    }
}

/// What a plugin has for this computer.
fn here(install: &Install) -> Option<&Build> {
    let processor = match std::env::consts::ARCH {
        "x86_64" => Processor::X86_64,
        "aarch64" => Processor::Aarch64,
        _ => return None,
    };

    let systems: &[System] = match std::env::consts::OS {
        // A program with everything in it starts on both.
        "linux" if has_glibc() => &[System::Linux, System::LinuxMusl],
        "linux" => &[System::LinuxMusl],
        "macos" => &[System::Macos],
        "windows" => &[System::Windows],
        _ => return None,
    };

    systems.iter().find_map(|system| build_for(install, *system, processor))
}

/// Whether programs for the usual kind of Linux start here. Keela itself starts on both kinds, so it says nothing.
fn has_glibc() -> bool {
    ["/lib64/ld-linux-x86-64.so.2", "/lib/ld-linux-aarch64.so.1"]
        .iter()
        .any(|loader| Path::new(loader).exists())
}

/// The file of a command in what is unpacked. A script has the same name on each system.
fn file_in(install: &Install, command: &Program) -> String {
    let end = if install.needs.is_some() { "" } else { EXE_SUFFIX };

    format!("{}{end}", command.file)
}

/// The Node.js of this computer, for a program that needs one.
fn node_for(install: &Install, strange: &[PathBuf]) -> Result<Option<PathBuf>, String> {
    let Some(Needs { node: oldest }) = &install.needs else { return Ok(None) };

    // A script on Windows looks for one ending after the other, so the same one is found here.
    let found = names_of(NODE).find_map(|name| search(&name).ok());

    let path = found.ok_or_else(|| {
        format!("it needs Node.js {oldest} or newer, and there is no `{NODE}` in the folders of `PATH`. Install that first")
    })?;

    trust::check(&path, strange)?;

    let here = ask(&path, NODE, &[PathBuf::from("--version")], strange).map_err(|why| {
        format!(
            "it needs Node.js {oldest} or newer, and {} does not say its version: {why}. Try `{NODE} --version`",
            path.display()
        )
    })?;

    match here {
        Some(here) if !compare(&here, oldest).is_lt() => Ok(Some(path)),

        here => Err(format!(
            "it needs Node.js {oldest} or newer, and {} is {}. Install a newer one first",
            path.display(),
            here.as_deref().unwrap_or("none that says its version")
        )),
    }
}

fn words_of(install: &Install) -> Vec<PathBuf> {
    install.version.iter().map(PathBuf::from).collect()
}

/// The version that a program says which has no command yet.
fn starts(
    program: &Path,
    install: &Install,
    strange: &[PathBuf],
) -> Result<Option<String>, String> {
    let words = words_of(install);

    // Only there does nothing read the first line of a script.
    if cfg!(windows)
        && let Some(node) = node_for(install, strange)?
    {
        let words: Vec<_> = std::iter::once(program.to_owned()).chain(words).collect();

        return ask(&node, &install.program, &words, strange);
    }

    ask(program, &install.program, &words, strange)
}

/// The version that a program says, or nothing when it says none.
fn ask(
    program: &Path,
    name: &str,
    words: &[PathBuf],
    strange: &[PathBuf],
) -> Result<Option<String>, String> {
    let programs = folders_of_programs(strange);

    let ended = Call {
        program,
        name,
        words,
        variables: &[],
        place: None,
        programs: programs.as_deref(),
        folder: None,
        until: Instant::now() + PATIENCE,
        most: PATIENCE,
    }
    .run()?;

    if ended.status != 0 {
        let why = ended.errors.lines().next().unwrap_or_default();

        return Err(format!("`{name}` ended with {}: {}", ended.status, printable(why)));
    }

    Ok(version_in(&ended.output).or_else(|| version_in(&ended.errors)).map(str::to_owned))
}

/// A name in a folder that nothing has.
fn free(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let names = (1..MOST_NAMES).map(|number| match number {
        1 => name.to_owned(),
        _ => format!("{name}+{number}"),
    });

    names
        .map(|name| folder.join(name))
        .find(|path| path.symlink_metadata().is_err())
        .ok_or_else(|| io::ErrorKind::AlreadyExists.into())
}

/// Removes every other version. One that still runs can stay on Windows, and goes the next time.
fn remove_others(around: &Path, keep: &[Option<PathBuf>]) {
    for other in fs::read_dir(around).into_iter().flatten().flatten() {
        let path = other.path();

        if keep.iter().flatten().all(|keep| path != *keep) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

pub(crate) fn is_same(one: &Path, other: &Path) -> bool {
    one.file_name() == other.file_name()
        && match (one.parent(), other.parent()) {
            (Some(one), Some(other)) => is_same_folder(one, other),
            _ => false,
        }
}

fn is_same_folder(one: &Path, other: &Path) -> bool {
    one == other
        || match (one.canonicalize(), other.canonicalize()) {
            (Ok(one), Ok(other)) => one == other,
            _ => false,
        }
}

/// Makes a command run a program. There is no moment without the command.
///
/// A script for Node.js says in its first line what runs it.
#[cfg(unix)]
fn link(at: &Path, to: &Path, _: bool) -> io::Result<()> {
    let around = at.parent().unwrap_or(Path::new("/"));

    let folder = Temporary::new_in(around, "link")?;
    let new = folder.path().join("new");

    std::os::unix::fs::symlink(to, &new)?;
    fs::rename(new, at)
}

/// The file that somebody calls by the name of a command.
fn file_of(command: &str) -> String {
    if cfg!(windows) { format!("{command}.cmd") } else { command.to_owned() }
}

/// A command that Keela put there, also when its folder is not in `PATH`.
pub(crate) fn command_of(name: &str) -> Option<PathBuf> {
    let at = folders::home()?.join(".local").join("bin").join(file_of(name));
    let programs = folders::data()?.join("programs");

    leads_to(&at).is_some_and(|to| is_inside_of(&to, &programs) && to.is_file()).then_some(at)
}

/// Whether a command that Keela put there has lost its program. On Windows the script is still a file then, and hides
/// every program of that name behind it.
pub(crate) fn is_left_over(at: &Path) -> bool {
    let programs = folders::data().map(|data| data.join("programs"));

    leads_to(at)
        .zip(programs)
        .is_some_and(|(to, programs)| is_inside_of(&to, &programs) && !to.is_file())
}

fn is_inside_of(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder) && path.components().all(|part| part != Component::ParentDir)
}

/// What Keela starts for one of its commands. The script in the place of a link cannot take every word.
pub(crate) fn runnable(at: PathBuf) -> PathBuf {
    leads_to(&at).filter(|_| cfg!(windows)).unwrap_or(at)
}

/// The program that a command of Keela runs.
#[cfg(unix)]
fn leads_to(at: &Path) -> Option<PathBuf> {
    at.read_link().ok()
}

/// A link needs rights on Windows that most people do not have, so a small script stands there.
#[cfg(not(unix))]
fn link(at: &Path, to: &Path, needs_node: bool) -> io::Result<()> {
    write_whole(at, script(to, needs_node).as_bytes(), false)
}

/// The script has the name of a variable instead of the folder of the user, whose letters it could not hold.
#[cfg(not(unix))]
const DATA: &str = "LOCALAPPDATA";

#[cfg(not(unix))]
fn leads_to(at: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(at).ok()?;

    let with_node = text
        .strip_prefix(FIND_NODE)
        .and_then(|text| text.strip_prefix('@')?.strip_prefix(CALL_NODE));

    let text = with_node.or_else(|| text.strip_prefix('@'))?;
    let program = text.strip_prefix('"')?.strip_suffix("\" %*\r\n")?;

    // Somebody wrote words of their own into it.
    if program.contains('"') {
        return None;
    }

    match program.strip_prefix(&format!("%{DATA}%\\")) {
        Some(below) => Some(PathBuf::from(std::env::var_os(DATA)?).join(below)),
        None => Some(PathBuf::from(program)),
    }
}

#[cfg(not(unix))]
fn script(to: &Path, needs_node: bool) -> String {
    let data = std::env::var_os(DATA).map(PathBuf::from);
    let below = data.and_then(|data| to.strip_prefix(data).ok().map(Path::to_owned));

    let program = match below {
        Some(below) => format!("%{DATA}%\\{}", below.display()),
        None => to.display().to_string(),
    };

    let (find, call) = if needs_node { (FIND_NODE, CALL_NODE) } else { ("", "") };

    format!("{find}@{call}\"{program}\" %*\r\n")
}
