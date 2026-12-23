//! The files of repositories that somebody fetched.
//!
//! All files of one commit are in one file here, whose name is their checksum. So no name from a
//! repository becomes a path on this computer, and what is used is what was compared.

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

/// How long another Keela can take to begin.
const MOST_WAITING: Duration = Duration::from_secs(10);

/// What this user fetched.
#[derive(Debug, Clone)]
pub struct Imports {
    folder: PathBuf,
    git: PathBuf,
}

/// The same while nobody else changes it.
#[derive(Debug)]
pub struct Fetching<'a> {
    imports: &'a Imports,
    _lock: File,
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
    #[error("another Keela fetches something right now. Try again once it is done")]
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

    /// The files with this checksum, compared with it again.
    ///
    /// # Errors
    ///
    /// Fails when somebody else could have written them, or they cannot be read.
    pub fn texts(&self, sha256: &str) -> Result<Kept, ImportsError> {
        // Only a checksum becomes a path.
        if !is_checksum(sha256) || !self.is_there()? {
            return Ok(Kept::Missing);
        }

        let path = self.path(sha256);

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

    /// Begins to fetch, which only one Keela does at a time.
    ///
    /// # Errors
    ///
    /// Fails when the folder cannot be used, or another Keela takes long.
    pub fn begin(&self) -> Result<Fetching<'_>, ImportsError> {
        folders::make_private(&self.folder).map_err(|error| self.failed(error))?;

        self.is_there()?;

        let path = self.folder.join(LOCK);

        let lock = folders::lock(&path, MOST_WAITING)
            .map_err(|error| ImportsError::File { path, error })?
            .ok_or(ImportsError::Busy)?;

        // Somebody ended the last one in the middle.
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();

            if path.extension().is_some_and(|ending| ending == PART) {
                let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
            }
        }

        Ok(Fetching { imports: self, _lock: lock })
    }

    fn path(&self, sha256: &str) -> PathBuf {
        self.folder.join(sha256).with_extension(ENDING)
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
    pub fn fetch(
        &self,
        address: &str,
        revision: &str,
        take: &Take,
    ) -> Result<Fetched, ImportsError> {
        let Taken { texts, left } = self.with_git(|git| git.take(address, revision, take))?;

        Ok(Fetched { sha256: sum_of(&texts), texts, left })
    }

    /// Keeps files for every later command.
    ///
    /// # Errors
    ///
    /// Fails when they cannot be written.
    pub fn keep(&self, fetched: &Fetched) -> Result<(), ImportsError> {
        let path = self.imports.path(&fetched.sha256);

        serde_json::to_vec(&fetched.texts)
            .map_err(io::Error::from)
            .and_then(|text| write_whole(&path, &text, false))
            .map_err(|error| ImportsError::File { path, error })
    }

    /// Lets Git work in an empty folder, which goes away afterwards.
    fn with_git<T>(
        &self,
        work: impl FnOnce(&Git<'_>) -> Result<T, GitError>,
    ) -> Result<T, ImportsError> {
        let Imports { folder, git } = self.imports;

        let folder = folder.join(format!("{}.{PART}", std::process::id()));

        fs::create_dir(&folder)
            .map_err(|error| ImportsError::File { path: folder.clone(), error })?;

        let done = work(&Git { program: git, folder: &folder });

        // What stays goes away the next time.
        let _ = fs::remove_dir_all(&folder);

        Ok(done?)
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
