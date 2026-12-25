//! Puts the program of a target on this computer, and takes it away again.
//!
//! Each program has a folder of its own that belongs to Keela, and the folder for the commands of the user has only a
//! link to it. So an older program stays whole until the new one is there, and nothing of somebody else is lost: what
//! has the name already moves aside, and comes back when Keela takes its own away.

use std::collections::{BTreeMap, BTreeSet};
use std::env::consts::EXE_SUFFIX;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use keela_target::{Build, Description, Install, LATEST, Processor, System, compare, version_in};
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

/// The folder beside the versions for what had the name of a command before.
const ASIDE: &str = "before";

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
    /// The checksum of its download.
    sha256: String,
    /// Its folder, with everything that came with it.
    folder: PathBuf,
    /// Each command, with the program that it runs.
    commands: BTreeMap<String, PathBuf>,
    /// What was there before, and where it is now.
    aside: BTreeMap<PathBuf, PathBuf>,
    /// The setups that want it, by their whole paths. It stays until none does.
    pub setups: BTreeSet<String>,
}

impl InstalledProgram {
    /// What comes back once it is gone.
    pub fn returns(&self) -> impl Iterator<Item = &Path> {
        self.aside.iter().filter(|(_, to)| to.symlink_metadata().is_ok()).map(|(from, _)| &**from)
    }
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
    /// The one that counts until then.
    pub before: Option<Found>,
    /// What else has one of the names, and moves aside.
    pub moved: Vec<PathBuf>,
    /// The other setups that have the program from Keela, too.
    pub others: BTreeSet<String>,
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
                .filter(|notes| notes.version == NOTE && notes.is_inside(&folder))
                .ok_or_else(|| {
                    format!(
                        "{} is damaged or of another Keela, so nobody knows which programs this one installed. Move it \
                         away, and Keela treats all of them as yours",
                        path.display()
                    )
                })?,
        };

        Ok(Self { folder, commands: home.join(".local").join("bin"), path, notes, _lock: lock })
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

    /// What has to be done so that a target has the version that a setup wants, or nothing when it has. `fixed` is the
    /// number that somebody has seen already for the newest one.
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
    ) -> Result<Option<Installing>, String> {
        let Description { name, title, install, .. } = target;

        let install =
            install.as_ref().ok_or_else(|| format!("the plugin for {title} installs nothing"))?;

        let downloads = Downloads::new(install, reach);
        let is_latest = version == LATEST;
        let failed = |why: &dyn std::fmt::Display| format!("cannot install {title}: {why}");

        let wanted = match fixed {
            Some(fixed) => fixed.to_owned(),
            None if is_latest => downloads.newest().map_err(|error| failed(&error))?,
            None => version.to_owned(),
        };

        let before = self.look(name, install, strange)?;

        let is_right = before.as_ref().is_some_and(|found| {
            let is_whole = !found.is_ours || self.is_whole(name, install);

            is_whole
                && found.version.as_deref().is_some_and(|here| {
                    here == wanted || (is_latest && compare(here, &wanted).is_gt())
                })
        });

        if is_right {
            return Ok(None);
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

        let sha256 = downloads.sha256(&wanted, build).map_err(|error| failed(&error))?;

        let moved = install.commands.iter().flat_map(|command| self.strangers(name, &command.name));

        let others = self.notes.programs.get(name).map(|program| program.setups.clone());
        let mut others = others.unwrap_or_default();

        others.remove(source);

        Ok(Some(Installing {
            target: name.clone(),
            title: title.clone(),
            commands: install.commands.iter().map(|command| command.name.clone()).collect(),
            version: wanted,
            is_latest,
            sha256,
            host: Downloads::host_of(build).to_owned(),
            at: self.at(&install.program),
            before,
            moved: moved.collect(),
            others,
            is_on_path,
            build: build.clone(),
            install: install.clone(),
        }))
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
            None => whole.join(format!("{}{EXE_SUFFIX}", install.commands[0].file)),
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
            let path = whole.join(format!("{}{EXE_SUFFIX}", command.file));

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
        let program = whole.join(format!("{}{EXE_SUFFIX}", program.file));

        let says = ask(&program, install, strange)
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
        let Installing { target, title, version, sha256, install, .. } = ready.of;
        let around = self.folder.join(target);

        let failed = |what: &Path, error: &io::Error| {
            format!("cannot install {title}: cannot write {}: {}", what.display(), cause(error))
        };

        let folder = free(&around, version).map_err(|error| failed(&around, &error))?;

        fs::rename(ready.folder.path().join("whole"), &folder)
            .map_err(|error| failed(&folder, &error))?;

        let before = self.notes.programs.get(target).cloned();

        let (mut aside, mut setups) = (BTreeMap::new(), BTreeSet::new());

        if let Some(before) = &before {
            aside.clone_from(&before.aside);
            setups.clone_from(&before.setups);
        }

        setups.insert(source.to_owned());

        let mut moves = Vec::new();

        for from in install.commands.iter().flat_map(|one| self.strangers(target, &one.name)) {
            let place = around.join(ASIDE);
            let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();

            folders::make_private(&place).map_err(|error| failed(&place, &error))?;

            let to = free(&place, &name).map_err(|error| failed(&place, &error))?;

            aside.insert(from.clone(), to.clone());
            moves.push((from, to));
        }

        let commands = install.commands.iter().map(|command| {
            (command.name.clone(), folder.join(format!("{}{EXE_SUFFIX}", command.file)))
        });

        let program = InstalledProgram {
            title: title.clone(),
            version: version.clone(),
            sha256: sha256.clone(),
            folder: folder.clone(),
            commands: commands.collect(),
            aside,
            setups,
        };

        // First, so that nobody takes something of Keela for theirs when this ends in the middle.
        self.notes.programs.insert(target.clone(), program.clone());
        self.write()?;

        fs::create_dir_all(&self.commands).map_err(|error| failed(&self.commands, &error))?;

        for (from, to) in moves {
            fs::rename(&from, to).map_err(|error| failed(&from, &error))?;
        }

        for (name, to) in &program.commands {
            let at = self.at(name);

            link(&at, to).map_err(|error| failed(&at, &error))?;
        }

        let gone = before.iter().flat_map(|before| &before.commands);

        for (name, to) in gone.filter(|(name, _)| !program.commands.contains_key(*name)) {
            self.unlink(name, to).map_err(|error| failed(&self.at(name), &error))?;
        }

        remove_others(&around, &folder);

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

            for (name, to) in &program.commands {
                self.unlink(name, to).map_err(|error| failed(&self.at(name), &error))?;
            }

            for (from, to) in &program.aside {
                if from.symlink_metadata().is_err() && to.symlink_metadata().is_ok() {
                    fs::rename(to, from).map_err(|error| failed(from, &error))?;
                }
            }

            match fs::remove_dir_all(&program.folder) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(&program.folder, &error));
                }

                _ => {}
            }

            // Each stays when something is in it that nobody asked about.
            let around = self.folder.join(target);
            let _ = fs::remove_dir(around.join(ASIDE));
            let _ = fs::remove_dir(around);

            self.notes.programs.remove(target);
        }

        self.write()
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

        trust::check(&path, strange)?;

        Ok(Some(Found {
            is_ours: is_same(&path, &at) && self.is_ours(target, &install.program),
            // One that does not start is no reason to stop. It is what somebody wants to replace.
            version: ask(&path, install, strange).unwrap_or_default(),
            path,
        }))
    }

    /// Whether each command is the one of Keela.
    fn is_whole(&self, target: &str, install: &Install) -> bool {
        install.commands.iter().all(|command| self.is_ours(target, &command.name))
    }

    fn is_ours(&self, target: &str, command: &str) -> bool {
        let program = self.notes.programs.get(target);

        program
            .and_then(|program| program.commands.get(command))
            .is_some_and(|to| is_link(&self.at(command), to))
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
        self.commands.join(if cfg!(windows) {
            format!("{command}.cmd")
        } else {
            command.to_owned()
        })
    }

    fn unlink(&self, command: &str, to: &Path) -> io::Result<()> {
        let at = self.at(command);

        // Somebody could have another one there by now.
        if is_link(&at, to) { fs::remove_file(at) } else { Ok(()) }
    }

    fn write(&self) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(&self.notes).map_err(|error| error.to_string())?;

        write_whole(&self.path, &text, false)
            .map_err(|error| format!("cannot write {}: {}", self.path.display(), cause(&error)))
    }
}

impl Notes {
    /// Whether every folder is one of Keela. Whatever is in one goes away with its program.
    fn is_inside(&self, folder: &Path) -> bool {
        self.programs.iter().all(|(target, program)| {
            let around = folder.join(target);

            let aside = around.join(ASIDE);

            program.folder.parent() == Some(&*around)
                && program.folder != aside
                && program.aside.values().all(|to| to.parent() == Some(&*aside))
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

/// The version that a program says, or nothing when it says none.
fn ask(program: &Path, install: &Install, strange: &[PathBuf]) -> Result<Option<String>, String> {
    let words: Vec<_> = install.version.iter().map(PathBuf::from).collect();

    let programs = folders_of_programs(strange);

    let ended = Call {
        program,
        name: &install.program,
        words: &words,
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

        return Err(format!(
            "`{}` ended with {}: {}",
            install.program,
            ended.status,
            printable(why)
        ));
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

/// Removes the older versions. One that still runs can stay on Windows, and goes the next time.
fn remove_others(around: &Path, folder: &Path) {
    for other in fs::read_dir(around).into_iter().flatten().flatten() {
        let path = other.path();

        if path != folder && other.file_name() != ASIDE {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn is_same(one: &Path, other: &Path) -> bool {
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
#[cfg(unix)]
fn link(at: &Path, to: &Path) -> io::Result<()> {
    let around = at.parent().unwrap_or(Path::new("/"));

    let folder = Temporary::new_in(around, "link")?;
    let new = folder.path().join("new");

    std::os::unix::fs::symlink(to, &new)?;
    fs::rename(new, at)
}

#[cfg(unix)]
fn is_link(at: &Path, to: &Path) -> bool {
    at.read_link().is_ok_and(|found| found == to)
}

/// A link needs rights on Windows that most people do not have, so a small script stands there.
#[cfg(not(unix))]
fn link(at: &Path, to: &Path) -> io::Result<()> {
    write_whole(at, script(to).as_bytes(), false)
}

#[cfg(not(unix))]
fn is_link(at: &Path, to: &Path) -> bool {
    fs::read_to_string(at).is_ok_and(|found| found == script(to))
}

/// The script has the name of a variable instead of the folder of the user, whose letters it could not hold.
#[cfg(not(unix))]
fn script(to: &Path) -> String {
    let data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let below = data.and_then(|data| to.strip_prefix(data).ok().map(Path::to_owned));

    let program = match below {
        Some(below) => format!("%LOCALAPPDATA%\\{}", below.display()),
        None => to.display().to_string(),
    };

    format!("@\"{program}\" %*\r\n")
}
