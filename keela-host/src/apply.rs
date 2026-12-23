//! Does what a plan says, all of it or nothing.
//!
//! Before the first change, a private copy of every file is kept. A failure puts them back right away, and
//! after a crash the next Keela finds the copy. It is deleted once all is well, because it can have secrets.

use std::collections::BTreeSet;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use keela_target::is_inside;
use serde::{Deserialize, Serialize};

use crate::ownership::{Ownership, OwnershipError};
use crate::plan::{FileChange, Plan, read_in};

/// The end of a name that a file has until it is complete.
const PART: &str = "keela-part";

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error("this plan has something in its way, or a secret without a value. Nothing was changed")]
    Blocked,
    #[error("an earlier change ended in the middle. Put its files back first")]
    Interrupted,
    #[error("{0} changed since the plan was made. Nothing was changed. Make the plan again")]
    Changed(String),
    #[error("cannot change {path}: {error}. Everything is as it was before")]
    Failed { path: String, error: io::Error },
    #[error(
        "cannot change {path}: {error}. These files could not be put back: {}. What they had is in {}, \
         which you can read and then delete", .left.join(", "), .copy.display()
    )]
    Stuck { path: String, error: io::Error, left: Vec<String>, copy: PathBuf },
    #[error("cannot open the folder {}: {error}", .path.display())]
    Folder { path: PathBuf, error: io::Error },
    #[error(transparent)]
    Ownership(#[from] OwnershipError),
}

/// What an interrupted change left behind, and what became of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovered {
    /// Everything had been done already.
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
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    path: String,
    before: Option<String>,
    after: Option<String>,
    /// The rights of the file on Unix.
    mode: Option<u32>,
}

impl Copy {
    /// Whether it leads nowhere else, because it is only a file that somebody could have changed.
    pub fn is_sound(&self) -> bool {
        self.files.iter().all(|file| is_inside(&file.path))
            && self.folders.iter().all(|folder| is_inside(folder))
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

    let folder = open(root)?;
    let mut files = Vec::new();
    let mut folders = BTreeSet::new();

    for file in &plan.files {
        let found = read_in(&folder, &file.path);
        let found = found.map_err(|_| ApplyError::Changed(file.path.clone()))?;

        if found.as_ref().map(|(text, _)| text) != file.before.as_ref() {
            return Err(ApplyError::Changed(file.path.clone()));
        }

        if file.after.is_some() {
            folders.extend(missing_folders(&folder, &file.path));
        }

        files.push(Kept {
            path: file.path.clone(),
            before: file.before.clone(),
            after: file.after.clone(),
            mode: mode_of(&folder, &file.path),
        });
    }

    let folders: Vec<_> = folders.into_iter().collect();
    let next =
        ownership.next(plan.owned.clone(), plan.made.clone(), plan.able.clone(), &folders)?;
    let copy = Copy { after: next.print()?, files, folders };

    // Only the owner or the rights are new, so nothing can be left half done.
    if copy.files.is_empty() {
        ownership.commit(next)?;

        return Ok(());
    }

    ownership.keep(&copy)?;

    let secret: BTreeSet<_> = plan
        .changes
        .iter()
        .filter(|change| !change.secrets.is_empty())
        .map(|change| change.part.path())
        .collect();

    for file in &plan.files {
        if let Err(error) = change(&folder, file, secret.contains(file.path.as_str())) {
            return Err(undo(&folder, &copy, ownership, &file.path, error));
        }
    }

    let unneeded = ownership.unneeded(&next);

    if let Err(error) = ownership.commit(next) {
        return Err(undo(&folder, &copy, ownership, "the record of what Keela owns", other(error)));
    }

    // An empty folder does no harm, so nothing fails because of one.
    for path in unneeded.iter().rev() {
        let _ = folder.remove_dir(path);
    }

    ownership.forget_copy()?;

    Ok(())
}

/// Puts the files back that an interrupted change left behind. Nothing comes back when there was none.
///
/// # Errors
///
/// Fails when a file is neither as it was before nor as the change left it, because then somebody else
/// worked on it. The error says where the copy is.
pub fn recover(root: &Path, ownership: &mut Ownership) -> Result<Option<Recovered>, ApplyError> {
    let Some(copy) = ownership.copy()? else { return Ok(None) };

    if copy.after == ownership.print()? {
        ownership.forget_copy()?;

        return Ok(Some(Recovered::Finished));
    }

    let left = restore(&open(root)?, &copy);

    if !left.is_empty() {
        return Err(ApplyError::Stuck {
            path: root.display().to_string(),
            error: io::Error::other("somebody else changed files after the interruption"),
            left,
            copy: ownership.copy_path(),
        });
    }

    ownership.forget_copy()?;

    Ok(Some(Recovered::Restored(copy.files.into_iter().map(|file| file.path).collect())))
}

fn open(root: &Path) -> Result<Dir, ApplyError> {
    Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|error| ApplyError::Folder { path: root.to_owned(), error })
}

fn other(error: OwnershipError) -> io::Error {
    io::Error::other(error)
}

/// Puts everything back after a failure, and says how that went.
fn undo(
    folder: &Dir,
    copy: &Copy,
    ownership: &mut Ownership,
    path: &str,
    error: io::Error,
) -> ApplyError {
    let path = path.to_owned();
    let left = restore(folder, copy);

    if !left.is_empty() {
        return ApplyError::Stuck { path, error, left, copy: ownership.copy_path() };
    }

    match ownership.forget_copy() {
        Ok(()) => ApplyError::Failed { path, error },
        Err(error) => error.into(),
    }
}

/// Gives the files that could not be put back.
fn restore(folder: &Dir, copy: &Copy) -> Vec<String> {
    let mut left = Vec::new();

    for Kept { path, before, after, mode } in &copy.files {
        let found = read_in(folder, path).map(|found| found.map(|(text, _)| text));

        let is_back = match found {
            Ok(found) if found == *before => set_mode(folder, path, *mode).is_ok(),

            Ok(found) if found == *after => match before {
                Some(text) => write_in(folder, path, text, *mode).is_ok(),
                None => folder.remove_file(path).is_ok(),
            },

            // Somebody else changed it since, and their work is not Keela's to throw away.
            _ => false,
        };

        if !is_back {
            left.push(path.clone());
        }
    }

    for path in copy.folders.iter().rev() {
        let _ = folder.remove_dir(path);
    }

    left
}

fn change(folder: &Dir, file: &FileChange, has_secret: bool) -> io::Result<()> {
    let Some(text) = &file.after else { return folder.remove_file(&file.path) };

    for path in missing_folders(folder, &file.path) {
        folder.create_dir(&path)?;
    }

    // A file keeps its rights. A new one with a secret is for its owner alone.
    let mode = match mode_of(folder, &file.path) {
        Some(mode) if file.is_executable => Some(mode | (mode & 0o444) >> 2),
        Some(mode) => Some(mode & !0o111),
        None if has_secret => Some(0o600),
        None if file.is_executable => Some(0o755),
        None => None,
    };

    write_in(folder, &file.path, text, mode)
}

/// The folders above a file that are not there yet, from the outside in.
fn missing_folders(folder: &Dir, path: &str) -> Vec<String> {
    let ends = path.match_indices('/').map(|(end, _)| &path[..end]);

    ends.filter(|path| !folder.exists(path)).map(str::to_owned).collect()
}

/// Writes a file that is there completely or as before.
fn write_in(folder: &Dir, path: &str, text: &str, mode: Option<u32>) -> io::Result<()> {
    let part = format!("{path}.{PART}");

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
        .and_then(|()| folder.rename(&part, folder, path));

    if written.is_err() {
        let _ = folder.remove_file(&part);
    }

    written
}

#[cfg(unix)]
fn mode_of(folder: &Dir, path: &str) -> Option<u32> {
    use cap_std::fs::PermissionsExt;

    folder.symlink_metadata(path).ok().map(|found| found.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn mode_of(_: &Dir, _: &str) -> Option<u32> {
    None
}

#[cfg(unix)]
fn set_mode(folder: &Dir, path: &str, mode: Option<u32>) -> io::Result<()> {
    use cap_std::fs::{Permissions, PermissionsExt};

    match mode {
        Some(mode) if mode_of(folder, path) != Some(mode) => {
            folder.set_permissions(path, Permissions::from_mode(mode))
        }

        _ => Ok(()),
    }
}

#[cfg(not(unix))]
fn set_mode(_: &Dir, _: &str, _: Option<u32>) -> io::Result<()> {
    Ok(())
}
