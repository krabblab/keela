//! Puts generated files into a folder of their own, and takes away only what Keela put there.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::{fs, process};

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use keela_target::is_inside;
use serde::{Deserialize, Serialize};

use crate::permissions::real;
use crate::rendered::Rendered;
use crate::targets::{checksum, is_checksum};

/// The file that remembers what Keela made in a folder.
pub const RECORD: &str = "keela-build.json";

/// The version of that file.
const VERSION: u32 = 1;

/// More than any build needs, so a broken record cannot fill the memory.
const MAX_RECORD_BYTES: u64 = 16_000_000;

#[derive(Debug, thiserror::Error)]
pub enum GeneratedError {
    #[error("{} is where a target reads its files, and nothing goes there by itself. Choose another folder with `--output`", .0.display())]
    Live(PathBuf),
    #[error("{} is there already, and Keela did not make it. Move it, or choose another folder with `--output`", .0.display())]
    Foreign(PathBuf),
    #[error("{} was changed after Keela made it. Move it, or choose another folder with `--output`", .0.display())]
    Changed(PathBuf),
    #[error("{} is damaged or from a later Keela, so nobody knows what belongs to Keela there. Choose another folder with `--output`", .0.display())]
    Record(PathBuf),
    #[error("{} has `..` behind a folder that is not there yet. Write the path without it", .0.display())]
    Unclear(PathBuf),
    #[error("cannot use {}: {error}", .path.display())]
    File { path: PathBuf, error: io::Error },
}

/// A folder for generated files.
pub struct Generated {
    shown: PathBuf,
    folder: Dir,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    /// While Keela changes the folder, a path can be there twice: as it was, and as it will be.
    files: Vec<Entry>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    sha256: String,
}

/// What Keela made: each path with the checksums it can have.
type Known = BTreeMap<String, BTreeSet<String>>;

impl Generated {
    /// Opens the folder, which is made when it is not there. None of `files` may be in a `live` place,
    /// where a target would read it at once.
    ///
    /// # Errors
    ///
    /// Fails before anything is made when it would be in such a place.
    pub fn open(
        folder: &Path,
        files: &[Rendered],
        live: &[PathBuf],
    ) -> Result<Self, GeneratedError> {
        let failed = |error| GeneratedError::File { path: folder.to_owned(), error };
        let place = resolved(folder)?;

        for path in live {
            let live = resolved(path)?;

            if files.iter().any(|file| place.join(&file.path).starts_with(&live)) {
                return Err(GeneratedError::Live(path.clone()));
            }
        }

        fs::create_dir_all(&place).map_err(failed)?;

        let folder_ = Dir::open_ambient_dir(&place, ambient_authority()).map_err(failed)?;

        Ok(Self { shown: folder.to_owned(), folder: folder_ })
    }

    /// Makes the folder hold exactly these files, and what others put there. When it stops halfway,
    /// doing it again finishes it.
    ///
    /// # Errors
    ///
    /// Fails before it changes a file when that would take away work of somebody else.
    pub fn put(&self, files: &[Rendered]) -> Result<(), GeneratedError> {
        let known = self.known()?;

        for (path, sums) in &known {
            if self.sum(path)?.is_some_and(|sum| !sums.contains(&sum)) {
                return Err(GeneratedError::Changed(self.shown.join(path)));
            }
        }

        let wanted: BTreeMap<_, _> = files.iter().map(|file| (file.path.as_str(), file)).collect();
        let is_stale = |path: &str| known.contains_key(path) && !wanted.contains_key(path);

        for path in wanted.keys() {
            self.look_above(path, &is_stale)?;

            if !known.contains_key(*path) && self.found(path)?.is_some() {
                return Err(GeneratedError::Foreign(self.shown.join(path)));
            }
        }

        let made: BTreeSet<_> = files
            .iter()
            .map(|file| Entry { path: file.path.clone(), sha256: checksum(file.text.as_bytes()) })
            .collect();

        let before = known.iter().flat_map(|(path, sums)| {
            sums.iter().map(|sum| Entry { path: path.clone(), sha256: sum.clone() })
        });

        self.remember(before.chain(made.iter().map(Entry::again)).collect())?;

        for path in known.keys().filter(|path| is_stale(path)) {
            self.remove(path)?;
        }

        for file in files {
            self.write(&file.path, file.text.as_bytes(), file.is_executable)?;
        }

        self.remember(made)
    }

    fn known(&self) -> Result<Known, GeneratedError> {
        let damaged = || GeneratedError::Record(self.shown.join(RECORD));

        let Some(found) = self.found(RECORD)? else {
            return Ok(Known::new());
        };

        if !found.is_file() {
            return Err(damaged());
        }

        let mut text = Vec::new();

        self.folder
            .open(RECORD)
            .and_then(|file| file.take(MAX_RECORD_BYTES + 1).read_to_end(&mut text))
            .map_err(|error| self.failed(RECORD, error))?;

        let record: Record = serde_json::from_slice(&text).map_err(|_| damaged())?;
        let is_sound = |entry: &Entry| is_inside(&entry.path) && is_checksum(&entry.sha256);

        if record.version != VERSION || !record.files.iter().all(is_sound) {
            return Err(damaged());
        }

        let mut known = Known::new();

        for Entry { path, sha256 } in record.files {
            known.entry(path).or_default().insert(sha256);
        }

        Ok(known)
    }

    fn remember(&self, files: BTreeSet<Entry>) -> Result<(), GeneratedError> {
        let record = Record { version: VERSION, files: files.into_iter().collect() };

        let mut text = serde_json::to_vec_pretty(&record)
            .map_err(|error| self.failed(RECORD, error.into()))?;

        text.push(b'\n');

        self.write(RECORD, &text, false)
    }

    /// Makes sure that each folder of a path is one, or can be made. A link is none, because it can
    /// lead to a file of somebody else.
    fn look_above(
        &self,
        path: &str,
        is_stale: &impl Fn(&str) -> bool,
    ) -> Result<(), GeneratedError> {
        for (end, _) in path.match_indices('/') {
            let above = &path[..end];

            match self.found(above)? {
                Some(found) if !found.is_dir() && !is_stale(above) => {
                    return Err(GeneratedError::Foreign(self.shown.join(above)));
                }

                Some(found) if found.is_dir() => {}
                _ => return Ok(()),
            }
        }

        Ok(())
    }

    fn found(&self, path: &str) -> Result<Option<cap_std::fs::Metadata>, GeneratedError> {
        match self.folder.symlink_metadata(path) {
            Ok(found) => Ok(Some(found)),

            // Below a file there is nothing.
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                Ok(None)
            }

            Err(error) => Err(self.failed(path, error)),
        }
    }

    /// The checksum of a file. What is no file has one that nothing has.
    fn sum(&self, path: &str) -> Result<Option<String>, GeneratedError> {
        let Some(found) = self.found(path)? else {
            return Ok(None);
        };

        if !found.is_file() {
            return Ok(Some(String::new()));
        }

        let text = self.folder.read(path).map_err(|error| self.failed(path, error))?;

        Ok(Some(checksum(&text)))
    }

    /// Writes a file at once, so nobody ever finds a part of it.
    fn write(&self, path: &str, text: &[u8], is_executable: bool) -> Result<(), GeneratedError> {
        let part = format!(".keela-{}.part", process::id());
        let failed = |error| self.failed(path, error);

        if let Some((above, _)) = path.rsplit_once('/') {
            self.folder.create_dir_all(above).map_err(failed)?;
        }

        let mut options = OpenOptions::new();

        options.write(true).create_new(true);

        #[cfg(unix)]
        cap_std::fs::OpenOptionsExt::mode(&mut options, if is_executable { 0o777 } else { 0o666 });

        #[cfg(not(unix))]
        let _ = is_executable;

        let mut file = self.folder.open_with(&part, &options).map_err(failed)?;
        let written = file.write_all(text).and_then(|()| file.sync_all());

        drop(file);

        written.and_then(|()| self.folder.rename(&part, &self.folder, path)).map_err(|error| {
            let _ = self.folder.remove_file(&part);

            failed(error)
        })
    }

    /// Removes a file, and each folder that is empty without it.
    fn remove(&self, path: &str) -> Result<(), GeneratedError> {
        match self.folder.remove_file(path) {
            Err(error)
                if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return Err(self.failed(path, error));
            }

            _ => {}
        }

        let mut path = path;

        while let Some((above, _)) = path.rsplit_once('/') {
            if self.folder.remove_dir(above).is_err() {
                break;
            }

            path = above;
        }

        Ok(())
    }

    fn failed(&self, path: &str, error: io::Error) -> GeneratedError {
        GeneratedError::File { path: self.shown.join(path), error }
    }
}

impl Entry {
    fn again(&self) -> Self {
        Self { path: self.path.clone(), sha256: self.sha256.clone() }
    }
}

/// Where a path really is, also when its last folders are not there yet.
fn resolved(path: &Path) -> Result<PathBuf, GeneratedError> {
    let failed = |error| GeneratedError::File { path: path.to_owned(), error };
    let whole = std::path::absolute(path).map_err(failed)?;

    let mut there = whole.as_path();
    let mut missing: Vec<OsString> = Vec::new();

    loop {
        match real(there) {
            Ok(found) => return Ok(missing.iter().rev().fold(found, |path, name| path.join(name))),

            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }

        // A link that leads nowhere is there, and could lead somewhere once its end is made.
        if fs::symlink_metadata(there).is_ok() {
            return Err(failed(io::Error::other("a link in it leads nowhere")));
        }

        let Some(Component::Normal(name)) = there.components().next_back() else {
            return Err(GeneratedError::Unclear(path.to_owned()));
        };

        missing.push(name.to_owned());
        there = there.parent().unwrap_or(there);
    }
}
