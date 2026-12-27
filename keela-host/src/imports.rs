//! The files of repositories that somebody fetched.
//!
//! All files of one commit are in one file here. Its name is a checksum of the address, the commit, the folder, and the
//! checksum of the files. So no name from a repository becomes a path on this computer, and what one
//! repository gave never passes for what another one has.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::time::Duration;

use keela_target::Left;

use crate::folders;
use crate::git::{self, Commit, Git, GitError, Take, Taken};
use crate::targets::{checksum, is_checksum, read_up_to, write_whole};

/// The texts of a whole repository in JSON, where a letter can need six.
const MOST_BYTES: u64 = 60_000_000;

const ENDING: &str = "json";

/// How the name of something ends that is not finished.
const PART: &str = "part";

const LOCK: &str = ".lock";

/// The folder for Git, beside the lock.
const WORK: &str = "work";

/// How long another Keela can take to write something down.
const MOST_WAITING: Duration = Duration::from_secs(10);

/// What this user fetched.
#[derive(Debug, Clone)]
pub struct Imports {
    folder: PathBuf,
    git: PathBuf,
}

/// A folder for Git, which only this Keela uses.
#[derive(Debug)]
pub struct Fetching<'a> {
    imports: &'a Imports,
    folder: PathBuf,
    /// Shows others that somebody still works here. It goes before the folder does.
    lock: Option<File>,
}

/// What was fetched while nobody else changes it, or a file with checksums. It is only held for a moment.
#[derive(Debug)]
pub struct Changing<'a> {
    imports: &'a Imports,
    _lock: File,
}

/// Where files come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    /// The address of a repository.
    pub git: &'a str,
    /// The whole ID of a commit.
    pub revision: &'a str,
    /// The folder in it where all paths start, instead of its top. Nothing outside of it counts.
    pub folder: Option<&'a str>,
}

/// The files of a repository at one commit, by their paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub texts: BTreeMap<String, String>,
    pub sha256: String,
    /// What looks like Keela source, and does not count.
    pub left: Vec<Left>,
}

/// What is here of something that was fetched once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// It was compared with its checksum just now.
    Same(BTreeMap<String, String>),
    Changed,
    Missing,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportsError {
    #[error("this computer has no folder for the caches of programs. Set `HOME`")]
    Homeless,
    #[error("{} is not closed to other people, so what is in there cannot be trusted. Remove it, and fetch again", .0.display())]
    Open(PathBuf),
    #[error("cannot use {}: {error}", path.display())]
    File { path: PathBuf, error: io::Error },
    #[error("another Keela writes down what it fetched right now. Try again once it is done")]
    Busy,
    #[error("{0}")]
    Git(#[from] GitError),
}

impl Imports {
    /// Those of this user. Their folder is only made once there is something to keep.
    ///
    /// # Errors
    ///
    /// Fails when nobody knows where that folder would be.
    pub fn open() -> Result<Self, ImportsError> {
        folders::caches()
            .map(|caches| Self::in_folder(caches.join("imports"), git::program().into()))
            .ok_or(ImportsError::Homeless)
    }

    /// Keeps them in a folder, and gets them with this program.
    pub fn in_folder(folder: PathBuf, git: PathBuf) -> Self {
        Self { folder, git }
    }

    /// The files that a repository gave for a commit, compared with their checksum again. A checksum alone
    /// says nothing about where they come from, and anybody can write one down for a repository that they
    /// want to look like.
    ///
    /// # Errors
    ///
    /// Fails when somebody else could have written them, or they cannot be read.
    pub fn texts(&self, place: Place<'_>, sha256: &str) -> Result<Kept, ImportsError> {
        if !is_checksum(sha256) || !self.is_there()? {
            return Ok(Kept::Missing);
        }

        let path = self.path(place, sha256);

        let text = match read_up_to(&path, MOST_BYTES) {
            Ok(text) => text.unwrap_or_default(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Kept::Missing),
            Err(error) => return Err(ImportsError::File { path, error }),
        };

        Ok(match serde_json::from_slice(&text) {
            Ok(texts) if sum_of(&texts) == sha256 => Kept::Same(texts),
            _ => Kept::Changed,
        })
    }

    /// Begins to fetch. Others can do the same at any time.
    ///
    /// # Errors
    ///
    /// Fails when the folder cannot be used.
    pub fn begin(&self) -> Result<Fetching<'_>, ImportsError> {
        // Nobody may take the new folder for an old one before it has its lock.
        let _changing = self.change()?;

        self.clean();

        let folder = self.folder.join(format!("{}.{PART}", std::process::id()));
        let failed = |error| ImportsError::File { path: folder.clone(), error };

        fs::create_dir_all(folder.join(WORK)).map_err(failed)?;

        let lock = folders::lock(&folder.join(LOCK), Duration::ZERO)
            .map_err(failed)?
            .ok_or(ImportsError::Busy)?;

        Ok(Fetching { imports: self, folder, lock: Some(lock) })
    }

    /// Waits until nobody else changes anything.
    ///
    /// # Errors
    ///
    /// Fails when the folder cannot be used, or another Keela takes long.
    pub fn change(&self) -> Result<Changing<'_>, ImportsError> {
        folders::make_private(&self.folder).map_err(|error| self.failed(error))?;
        self.is_there()?;

        let path = self.folder.join(LOCK);

        let lock = folders::lock(&path, MOST_WAITING)
            .map_err(|error| ImportsError::File { path, error })?
            .ok_or(ImportsError::Busy)?;

        Ok(Changing { imports: self, _lock: lock })
    }

    /// Removes what others left behind when somebody ended them in the middle. Whoever calls this keeps
    /// everybody else from changing anything.
    fn clean(&self) {
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();

            if path.extension().is_none_or(|ending| ending != PART) {
                continue;
            }

            if !path.is_dir() {
                let _ = fs::remove_file(&path);

                continue;
            }

            // The system lets go of a lock with the process that had it.
            if let Ok(Some(lock)) = folders::lock(&path.join(LOCK), Duration::ZERO) {
                drop(lock);

                let _ = fs::remove_dir_all(&path);
            }
        }
    }

    fn path(&self, Place { git, revision, folder }: Place<'_>, sha256: &str) -> PathBuf {
        let folder = folder.map(|folder| format!("{folder}\n")).unwrap_or_default();

        // None of them has a new line in it.
        let name = checksum(format!("{git}\n{revision}\n{folder}{sha256}\n").as_bytes());

        self.folder.join(name).with_extension(ENDING)
    }

    /// Whether there is a folder yet. One that is open to others is an error.
    fn is_there(&self) -> Result<bool, ImportsError> {
        match fs::metadata(&self.folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(self.failed(error)),
            Ok(_) if folders::is_private(&self.folder) => Ok(true),
            Ok(_) => Err(ImportsError::Open(self.folder.clone())),
        }
    }

    fn failed(&self, error: io::Error) -> ImportsError {
        ImportsError::File { path: self.folder.clone(), error }
    }
}

impl Fetching<'_> {
    /// Asks a repository which commit a branch or a tag stands for. Without a name, it is the branch that the
    /// repository shows first.
    ///
    /// # Errors
    ///
    /// Fails when nobody answers, or there is no such name.
    pub fn find(&self, address: &str, name: Option<&str>) -> Result<Commit, ImportsError> {
        self.with_git(|git| git.find(address, name))
    }

    /// Gets the files of one commit, and keeps nothing yet.
    ///
    /// # Errors
    ///
    /// Fails when they cannot be had, or are too many or too large.
    pub fn fetch(&self, place: Place<'_>, take: &Take) -> Result<Fetched, ImportsError> {
        let Taken { texts, left } = self.with_git(|git| git.take(place, take))?;

        Ok(Fetched { sha256: sum_of(&texts), texts, left })
    }

    /// Lets Git work in an empty folder, which goes away afterwards.
    fn with_git<T>(
        &self,
        work: impl FnOnce(&Git<'_>) -> Result<T, GitError>,
    ) -> Result<T, ImportsError> {
        let folder = self.folder.join(WORK);
        let failed = |error| ImportsError::File { path: folder.clone(), error };

        fs::remove_dir_all(&folder).and_then(|()| fs::create_dir(&folder)).map_err(failed)?;

        Ok(work(&Git { program: &self.imports.git, folder: &folder })?)
    }
}

impl Drop for Fetching<'_> {
    fn drop(&mut self) {
        // Windows removes no file that somebody has open.
        self.lock.take();

        // What stays goes away the next time.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Changing<'_> {
    /// Keeps the files that a repository gave for a commit, for every later command.
    ///
    /// # Errors
    ///
    /// Fails when they cannot be written.
    pub fn keep(&self, place: Place<'_>, fetched: &Fetched) -> Result<(), ImportsError> {
        let path = self.imports.path(place, &fetched.sha256);

        serde_json::to_vec(&fetched.texts)
            .map_err(io::Error::from)
            .and_then(|text| write_whole(&path, &text, false))
            .map_err(|error| ImportsError::File { path, error })
    }
}

/// The checksum of names and contents, in the order of the names. It is the one that this gives:
/// `sha256sum FILE... | sha256sum`.
fn sum_of(texts: &BTreeMap<String, String>) -> String {
    let list = texts.iter().fold(String::new(), |mut list, (path, text)| {
        let _ = writeln!(list, "{}  {path}", checksum(text.as_bytes()));

        list
    });

    checksum(list.as_bytes())
}
