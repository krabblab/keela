//! Does what a plan says, all of it or nothing.
//!
//! Before the first change, a private copy of every file is kept. A failure puts them back right away, and
//! after a crash the next Keela finds the copy. It is deleted once all is well, because it can have secrets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cap_std::fs::{Metadata, OpenOptions};
use keela_target::{Format, is_inside};
use serde::{Deserialize, Serialize};

use crate::elsewhere::Root;
use crate::folders;
use crate::ownership::Part;
use crate::ownership::{Ownership, OwnershipError};
use crate::plan::{FileChange, Plan, read_in};

/// The end of a name that a file has until it is complete.
const PART: &str = "keela-part";

/// Longer than an agent needs to write one file.
const MOST_WAITING: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error("this plan has something in its way, or a secret without a value. Nothing was changed")]
    Blocked,
    #[error("an earlier change ended in the middle. Put its files back first")]
    Interrupted,
    #[error("{0} changed since the plan was made. Nothing was changed. Make the plan again")]
    Changed(String),
    #[error(
        "{0} is locked, because its agent changes a file of this plan right now. Keela changed nothing now. \
         Try again, and stop the agent when it stays like this"
    )]
    Busy(String),
    #[error(
        "cannot lock {path}, which its agent does before it changes a file: {error}. Keela changed \
         nothing now"
    )]
    Locked { path: String, error: io::Error },
    #[error("cannot change {path}: {error}. Everything is as it was before")]
    Failed { path: String, error: io::Error },
    #[error(
        "cannot change {path}: {error}. These files could not be put back: {}. What they had is in {}, \
         which you can read and then delete", .left.join(", "), .copy.display()
    )]
    Stuck { path: String, error: io::Error, left: Vec<String>, copy: PathBuf },
    #[error(
        "an earlier change ended in the middle, and its files cannot go back now: {0}. Put that folder back first"
    )]
    Away(String),
    #[error(
        "everything was changed, but {} is still there, with the files from before. Delete it, because it \
         can have secrets: {error}", .copy.display()
    )]
    Kept { copy: PathBuf, error: Box<OwnershipError> },
    #[error(
        "an earlier change is not complete, because {path} cannot be changed: {error}. Solve that, and \
         run this again"
    )]
    Unfinished { path: String, error: io::Error },
    #[error("cannot open the folder {}: {error}", .path.display())]
    Folder { path: PathBuf, error: io::Error },
    #[error(transparent)]
    Ownership(#[from] OwnershipError),
}

/// What an interrupted change left behind, and what became of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    /// The change is complete now.
    Finished,
    /// These files are again as they were before.
    Restored(Vec<String>),
}

/// The files before a change, so that they can come back.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Copy {
    /// The checksum of the record once everything is done.
    pub after: String,
    files: Vec<Kept>,
    /// The folders that have to be made, from the outside in.
    pub folders: Vec<String>,
    /// The folders that Keela made once and needs no more after this.
    pub unneeded: Vec<String>,
    /// What to hold while the files are put back.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    locks: BTreeSet<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    path: String,
    before: State,
    after: State,
}

/// A file, or that there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    text: Option<String>,
    /// The rights on Unix. Without them, a new file gets the usual ones.
    mode: Option<u32>,
}

impl State {
    fn read(folder: &Root, path: &str) -> io::Result<Self> {
        let found = read_in(folder, path).map_err(io::Error::other)?;

        Ok(Self { text: found.map(|(text, _)| text), mode: mode_of(folder, path) })
    }

    /// Whether a file is like this. One that got the usual rights can have any.
    fn is(&self, found: &Self) -> bool {
        self.text == found.text && (self.mode.is_none() || self.mode == found.mode)
    }
}

impl Copy {
    /// Whether it leads nowhere else, because it is only a file that somebody could have changed.
    pub fn is_sound(&self) -> bool {
        self.files.iter().all(|file| is_inside(&file.path))
            && self.locks.iter().all(|lock| is_inside(lock))
            && self.folders.iter().chain(&self.unneeded).all(|folder| is_inside(folder))
    }
}

/// Does everything that a plan says, and writes down what Keela owns then.
///
/// # Errors
///
/// Fails when a file is not as the plan found it, or when it cannot be written. All files are then as
/// before, or the error says which are not and where their copy is.
pub fn apply(root: &Path, plan: &Plan, ownership: &mut Ownership) -> Result<(), ApplyError> {
    if !plan.conflicts.is_empty() || !plan.missing.is_empty() {
        return Err(ApplyError::Blocked);
    }

    if ownership.copy()?.is_some() {
        return Err(ApplyError::Interrupted);
    }

    let folder = open(root, ownership)?;

    let locks = plan.files.iter().filter_map(|file| plan.locks.get(&file.path));
    let locks: BTreeSet<_> = locks.flat_map(BTreeMap::values).cloned().collect();
    let _held = hold(&folder, &locks)?;

    let mut files = Vec::new();
    let mut folders = BTreeSet::new();

    for file in &plan.files {
        let changed = || ApplyError::Changed(file.path.clone());
        let before = State::read(&folder, &file.path).map_err(|_| changed())?;

        if before.text != file.before {
            return Err(changed());
        }

        if file.after.is_some() {
            folders.extend(missing_folders(&folder, &file.path));
        }

        // Other systems have no such rights. Expecting them there makes each file look like the work of
        // somebody else, which an undo leaves alone.
        let mode = file
            .after
            .as_ref()
            .filter(|_| cfg!(unix))
            .and_then(|_| next_mode(before.mode, file, plan, ownership));

        let after = State { text: file.after.clone(), mode };

        files.push(Kept { path: file.path.clone(), before, after });
    }

    // After a crash, an agent that goes on writing makes it hard to put a file back, so theirs come last.
    files.sort_by_key(|file| plan.locks.contains_key(&file.path));

    let folders: Vec<_> = folders.into_iter().collect();

    let next = ownership.next(
        plan.owned.clone(),
        plan.made.clone(),
        plan.able.clone(),
        plan.unended.clone(),
        plan.locks.clone(),
        &folders,
    )?;

    let unneeded = ownership.unneeded(&next);

    // Without a file, only the record is new, and that is written at once.
    if files.is_empty() {
        ownership.commit(next)?;
        remove_folders(&folder, &unneeded);

        return Ok(());
    }

    let copy = Copy { after: next.print()?, files, folders, unneeded, locks };

    ownership.keep(&copy)?;

    for (index, file) in copy.files.iter().enumerate() {
        if let Err(error) = put(&folder, file, &file.before, &file.after) {
            return Err(undo(&folder, &copy, index, ownership, error));
        }
    }

    settle(&folder, &copy);

    if let Err(error) = ownership.commit(next) {
        return Err(undo(&folder, &copy, copy.files.len(), ownership, io::Error::other(error)));
    }

    remove_folders(&folder, &copy.unneeded);

    ownership
        .forget_copy()
        .map_err(|error| ApplyError::Kept { copy: ownership.copy_path(), error: Box::new(error) })
}

/// Settles what an interrupted change left behind. Nothing comes back when there was none.
///
/// # Errors
///
/// Fails when a file is neither as it was before nor as the change left it, because then somebody else
/// worked on it. The error says where the copy is.
pub fn recover(root: &Path, ownership: &mut Ownership) -> Result<Option<Recovered>, ApplyError> {
    let Some(copy) = ownership.copy()? else { return Ok(None) };

    let folder = open(root, ownership)?;

    if let Some(why) = copy.files.iter().find_map(|file| folder.away(&file.path)) {
        return Err(ApplyError::Away(why.to_owned()));
    }

    let _held = hold(&folder, &copy.locks)?;

    // The record comes last, so it is all meant to be there. After a power cut, a file can still be old.
    if copy.after == ownership.print()? {
        for file in &copy.files {
            remove_part(&folder, &file.path);

            // Whatever somebody else made of a file since then is right as it is.
            let is_old = State::read(&folder, &file.path).is_ok_and(|found| file.before.is(&found));

            if is_old {
                put(&folder, file, &file.before, &file.after)
                    .map_err(|error| ApplyError::Unfinished { path: file.path.clone(), error })?;
            }
        }

        settle(&folder, &copy);
        remove_folders(&folder, &copy.unneeded);
        ownership.forget_copy()?;

        return Ok(Some(Recovered::Finished));
    }

    let left = restore(&folder, &copy, copy.files.len());

    if !left.is_empty() {
        return Err(stuck(root, left, ownership));
    }

    ownership.forget_copy()?;

    Ok(Some(Recovered::Restored(copy.files.into_iter().map(|file| file.path).collect())))
}

fn stuck(root: &Path, left: Vec<String>, ownership: &Ownership) -> ApplyError {
    ApplyError::Stuck {
        path: root.display().to_string(),
        error: io::Error::other(
            "an earlier change ended in the middle, and somebody changed files since",
        ),
        left,
        copy: ownership.copy_path(),
    }
}

fn open(root: &Path, ownership: &Ownership) -> Result<Root, ApplyError> {
    Root::open(root, ownership.elsewhere())
        .map_err(|error| ApplyError::Folder { path: root.to_owned(), error })
}

/// Holds what agents lock, until the result is dropped. An agent that never locked its file has not written there,
/// and Keela leaves no file behind that nobody asked for.
fn hold(folder: &Root, locks: &BTreeSet<String>) -> Result<Vec<File>, ApplyError> {
    let mut held = Vec::new();

    for path in locks {
        let failed = |error| ApplyError::Locked { path: path.clone(), error };

        let is_file = |found: &Metadata| match found.is_file() {
            true => Ok(()),
            false => Err(failed(io::Error::other("it is no file"))),
        };

        match folder.metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            found => is_file(&found.map_err(failed)?)?,
        }

        let mut options = OpenOptions::new();

        options.read(true);

        // Somebody could put a pipe there just now, and opening one waits for its other end.
        #[cfg(unix)]
        cap_std::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);

        let file = folder.open_with(path, &options).map_err(failed)?;

        is_file(&file.metadata().map_err(failed)?)?;

        let file = folders::hold(file.into_std(), MOST_WAITING).map_err(failed)?;

        held.push(file.ok_or_else(|| ApplyError::Busy(path.clone()))?);
    }

    Ok(held)
}

/// Puts back the files that were changed, and says how that went. The one that failed is still as it was.
fn undo(
    folder: &Root,
    copy: &Copy,
    changed: usize,
    ownership: &mut Ownership,
    error: io::Error,
) -> ApplyError {
    let path = copy.files.get(changed).map_or("the record of what Keela owns", |file| &file.path);
    let path = path.to_owned();
    let left = restore(folder, copy, changed);

    if !left.is_empty() {
        return ApplyError::Stuck { path, error, left, copy: ownership.copy_path() };
    }

    match ownership.forget_copy() {
        Ok(()) => ApplyError::Failed { path, error },
        Err(error) => error.into(),
    }
}

/// Puts the first files back, and gives the ones that it could not. Somebody else can have changed one
/// since, and their work is not Keela's to throw away.
fn restore(folder: &Root, copy: &Copy, changed: usize) -> Vec<String> {
    let mut left = Vec::new();

    for file in &copy.files {
        remove_part(folder, &file.path);
    }

    for file in &copy.files[..changed] {
        let found = State::read(folder, &file.path);

        let is_back = match found {
            Ok(found) if file.before.is(&found) => true,

            Ok(found) if file.after.is(&found) => put(folder, file, &found, &file.before).is_ok(),

            // Only its rights are different, and somebody else chose them.
            Ok(found) => file.before.text == found.text,
            Err(_) => false,
        };

        if !is_back {
            left.push(file.path.clone());
        }
    }

    settle(folder, copy);
    remove_folders(folder, &copy.folders);

    left
}

/// Changes one file, unless it is not as expected any more.
fn put(folder: &Root, Kept { path, .. }: &Kept, now: &State, next: &State) -> io::Result<()> {
    let is_expected = || {
        if State::read(folder, path)?.text == now.text {
            Ok(())
        } else {
            Err(io::Error::other("somebody else changed it just now"))
        }
    };

    let Some(text) = &next.text else {
        return is_expected().and_then(|()| match now.text {
            Some(_) => folder.remove_file(path),
            None => Ok(()),
        });
    };

    for path in missing_folders(folder, path) {
        folder.create_dir(&path)?;
    }

    write_in(folder, path, text, next.mode, is_expected)
}

/// Whether a file gets a secret now, and is for its owner alone when Keela made it.
pub(crate) fn gets_secret(plan: &Plan, path: &str) -> bool {
    let mut changes = plan.changes.iter().filter(|change| change.part.path() == path);

    // People put their keys into a file with variables, also when this setup has none.
    let is_env = |part: &Part| matches!(part, Part::Entry { format: Format::Env, .. });

    changes.any(|change| !change.secrets.is_empty() || is_env(&change.part))
}

/// The rights that a file gets. One that is there keeps its own, and a new one with a secret is for its
/// owner alone.
fn next_mode(
    now: Option<u32>,
    file: &FileChange,
    plan: &Plan,
    ownership: &Ownership,
) -> Option<u32> {
    let has_secret = gets_secret(plan, &file.path);

    let is_ours = || {
        let mut made = ownership.made().iter();

        made.any(|made| made.path == file.path && made.key.is_empty())
    };

    match now {
        Some(mode) if has_secret && is_ours() => Some(mode & 0o700),
        Some(mode) if file.is_executable && mode & 0o100 == 0 => Some(mode | (mode & 0o444) >> 2),
        Some(mode) if file.is_executable => Some(mode),
        Some(mode) => Some(mode & !0o111),
        None if has_secret => Some(0o600),
        None if file.is_executable => Some(0o755),
        None => None,
    }
}

/// Makes sure that the names of the files are on the disk, and not only what is in them. Not every
/// system can do that, and without it a power cut only makes the next Keela do more.
fn settle(folder: &Root, copy: &Copy) {
    let files = copy.files.iter().map(|file| file.path.as_str());

    // A new folder has a name in the one above it, too.
    let mut parents: BTreeSet<_> = files.flat_map(|path| folder.above(path)).collect();

    parents.insert(".");

    if cfg!(unix) {
        for path in parents {
            let _ = folder.open_file(path).and_then(|folder| folder.sync_all());
        }
    }
}

/// An empty folder does no harm, so nothing fails because of one.
fn remove_folders(folder: &Root, paths: &[String]) {
    for path in paths.iter().rev() {
        let _ = folder.remove_dir(path);
    }
}

fn part_of(path: &str) -> String {
    format!("{path}.{PART}")
}

/// Removes what is left of a file that was not complete yet. It can have a secret.
fn remove_part(folder: &Root, path: &str) {
    let _ = folder.remove_file(&part_of(path));
}

/// The folders above a file that are not there yet, from the outside in.
fn missing_folders(folder: &Root, path: &str) -> Vec<String> {
    folder.above(path).filter(|path| !folder.exists(path)).map(str::to_owned).collect()
}

/// Writes a file that is there completely or as before. The last look comes when all is ready, so that an
/// edit of somebody else has the shortest moment to get lost.
fn write_in(
    folder: &Root,
    path: &str,
    text: &str,
    mode: Option<u32>,
    last_look: impl Fn() -> io::Result<()>,
) -> io::Result<()> {
    let part = part_of(path);

    // One that was left behind is of Keela, and could be a link by now.
    match folder.remove_file(&part) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),

        _ => {}
    }

    let mut options = OpenOptions::new();

    options.write(true).create_new(true);

    // Closed from the start, because rights that come later leave a moment for others to read it.
    #[cfg(unix)]
    if let Some(mode) = mode {
        cap_std::fs::OpenOptionsExt::mode(&mut options, mode & 0o700);
    }

    let written = folder.open_with(&part, &options).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });

    let written = written
        .and_then(|()| set_mode(folder, &part, mode))
        .and_then(|()| last_look())
        .and_then(|()| folder.rename(&part, path));

    if written.is_err() {
        let _ = folder.remove_file(&part);
    }

    written
}

#[cfg(unix)]
fn mode_of(folder: &Root, path: &str) -> Option<u32> {
    use cap_std::fs::PermissionsExt;

    folder.symlink_metadata(path).ok().map(|found| found.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn mode_of(_: &Root, _: &str) -> Option<u32> {
    None
}

#[cfg(unix)]
fn set_mode(folder: &Root, path: &str, mode: Option<u32>) -> io::Result<()> {
    use cap_std::fs::{Permissions, PermissionsExt};

    match mode {
        Some(mode) if mode_of(folder, path) != Some(mode) => {
            folder.set_permissions(path, Permissions::from_mode(mode))
        }

        _ => Ok(()),
    }
}

#[cfg(not(unix))]
fn set_mode(_: &Root, _: &str, _: Option<u32>) -> io::Result<()> {
    Ok(())
}
