//! Puts generated files into a folder of their own, and takes away only what Keela put there.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use keela_target::{Description, Location, Scope, is_inside};
use serde::{Deserialize, Serialize};

use crate::folders;
use crate::permissions::real;
use crate::rendered::Rendered;
use crate::targets::{checksum, is_checksum};

/// The file that remembers what Keela made in a folder.
pub const RECORD: &str = "keela-build.json";

/// A file that is not finished.
const PART: &str = ".keela-build.part";

const MOST_WAITING: Duration = Duration::from_secs(10);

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
    #[error("{} is damaged, from a later Keela, or has files of a target that is not installed. If a target is missing, install it again. Otherwise choose another folder with `--output`", .0.display())]
    Record(PathBuf),
    #[error("{} has `..` behind a folder that is not there yet. Write the path without it", .0.display())]
    Unclear(PathBuf),
    #[error("another Keela builds right now. Try again once it is done")]
    Busy,
    #[error("cannot use {}: {error}", .path.display())]
    File { path: PathBuf, error: io::Error },
}

/// A folder for generated files.
pub struct Generated<'t> {
    shown: PathBuf,
    place: PathBuf,
    folder: Dir,
    around: Around<'t>,
}

/// What is around such a folder.
struct Around<'t> {
    /// Each target that is installed.
    targets: &'t [Description],
    live: Vec<Live>,
}

/// Where a target reads its files, in small letters, because some disks do not tell them apart.
struct Live {
    /// The file or the folder, or the folder around the names of a pattern.
    path: PathBuf,
    pattern: Option<Location>,
    shown: PathBuf,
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

impl<'t> Generated<'t> {
    /// Makes a folder hold exactly these files, and what others put there. When it stops halfway, doing it
    /// again finishes it. The first part of each path is the name of its target. Nothing goes where a
    /// target reads: in the `projects`, in one that has the folder inside, or in the home of the user.
    ///
    /// # Errors
    ///
    /// Fails before it changes a file when that would take away work of somebody else, or reach an agent.
    pub fn put(
        folder: &Path,
        files: &[Rendered],
        targets: &'t [Description],
        projects: &[PathBuf],
    ) -> Result<(), GeneratedError> {
        let failed = |error| GeneratedError::File { path: folder.to_owned(), error };
        let place = resolved(folder)?;
        let around = Around::new(targets, projects, &place);

        around.look(&place)?;
        around.look(&place.join(RECORD))?;

        for file in files {
            around.look(&place.join(&file.path))?;
        }

        let _lock = lock()?;

        fs::create_dir_all(&place).map_err(failed)?;

        let opened = Dir::open_ambient_dir(&place, ambient_authority()).map_err(failed)?;
        let folder = Self { shown: folder.to_owned(), folder: opened, place, around };

        folder.fill(files)
    }

    fn fill(&self, files: &[Rendered]) -> Result<(), GeneratedError> {
        let known = self.known()?;

        for (path, sums) in &known {
            // A record can come with a project of somebody else.
            self.around.look(&self.place.join(path))?;
            self.look_for_links(path)?;

            if self.sum(path)?.is_some_and(|sum| !sums.contains(&sum)) {
                return Err(GeneratedError::Changed(self.shown.join(path)));
            }
        }

        let wanted: BTreeMap<_, _> = files.iter().map(|file| (file.path.as_str(), file)).collect();
        let is_stale = |path: &str| known.contains_key(path) && !wanted.contains_key(path);

        for path in wanted.keys() {
            self.look_above(path, &is_stale)?;

            if !known.contains_key(*path) && !self.is_free(path, &known, &is_stale)? {
                return Err(GeneratedError::Foreign(self.shown.join(path)));
            }
        }

        let made: BTreeSet<_> = files
            .iter()
            .map(|file| Entry { path: file.path.clone(), sha256: checksum(file.text.as_bytes()) })
            .collect();

        // They go under the old record. So no record ever has a file and a folder of one name, or one file
        // in different letters, and a build that stops here is like one that never began.
        for path in known.keys().filter(|path| is_stale(path)) {
            self.remove(path)?;
        }

        // A new record with a folder where it says there is a file would look like a change of somebody.
        for path in wanted.keys() {
            self.clear(path);
        }

        let before = known.iter().filter(|(path, _)| !is_stale(path)).flat_map(|(path, sums)| {
            sums.iter().map(|sum| Entry { path: path.clone(), sha256: sum.clone() })
        });

        self.remember(before.chain(made.iter().map(Entry::again)).collect())?;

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

        let is_sound = |entry: &Entry| {
            is_inside(&entry.path)
                && is_checksum(&entry.sha256)
                && self.around.can_have(&entry.path)
        };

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

    /// Makes sure that a path leads nowhere else, whatever a record says.
    fn look_for_links(&self, path: &str) -> Result<(), GeneratedError> {
        for (end, _) in path.match_indices('/') {
            let above = &path[..end];

            if self.found(above)?.is_some_and(|found| found.is_symlink()) {
                return Err(GeneratedError::Foreign(self.shown.join(above)));
            }
        }

        Ok(())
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

    /// Whether a new file can have this path, once what is stale is gone.
    fn is_free(
        &self,
        path: &str,
        known: &Known,
        is_stale: &impl Fn(&str) -> bool,
    ) -> Result<bool, GeneratedError> {
        match self.found(path)? {
            None => Ok(true),
            Some(found) if found.is_dir() => self.is_all_stale(path, known, is_stale),

            // Some disks find `Reviewer` as `reviewer`, which was the name until now.
            Some(_) => {
                let is_same = |other: &String| is_stale(other) && other.eq_ignore_ascii_case(path);

                Ok(known.keys().any(is_same) && !self.is_exact(path)?)
            }
        }
    }

    fn is_all_stale(
        &self,
        folder: &str,
        known: &Known,
        is_stale: &impl Fn(&str) -> bool,
    ) -> Result<bool, GeneratedError> {
        let names = self.names(folder)?;

        for name in &names {
            let path = format!("{folder}/{name}");
            let is_folder = self.found(&path)?.is_some_and(|found| found.is_dir());

            let is_gone = if is_folder {
                self.is_all_stale(&path, known, is_stale)?
            } else {
                is_stale(&path)
            };

            if !is_gone {
                return Ok(false);
            }
        }

        // An empty one is of Keela when something of it was in there.
        let inside = format!("{folder}/");

        Ok(known.keys().any(|path| path.starts_with(&inside)))
    }

    /// Whether each part of a path is there in the same letters.
    fn is_exact(&self, path: &str) -> Result<bool, GeneratedError> {
        let mut above = ".".to_owned();

        for name in path.split('/') {
            if !self.names(&above)?.iter().any(|other| other == name) {
                return Ok(false);
            }

            above = format!("{above}/{name}");
        }

        Ok(true)
    }

    fn names(&self, folder: &str) -> Result<Vec<String>, GeneratedError> {
        let failed = |error| self.failed(folder, error);
        let entries = self.folder.read_dir(folder).map_err(failed)?;

        entries
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<_>>()
            .map_err(failed)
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

        // One that stopped halfway left it, because only one Keela builds at a time.
        let _ = self.folder.remove_file(PART);

        let mut file =
            self.folder.open_with(PART, &options).map_err(|error| self.failed(PART, error))?;

        let written = file.write_all(text).and_then(|()| file.sync_all());

        drop(file);

        written.and_then(|()| self.folder.rename(PART, &self.folder, path)).map_err(|error| {
            let _ = self.folder.remove_file(PART);

            failed(error)
        })
    }

    /// Removes empty folders where a file belongs. What has something in it stays.
    fn clear(&self, folder: &str) {
        if !matches!(self.found(folder), Ok(Some(found)) if found.is_dir()) {
            return;
        }

        for name in self.names(folder).unwrap_or_default() {
            self.clear(&format!("{folder}/{name}"));
        }

        let _ = self.folder.remove_dir(folder);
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
            match self.folder.remove_dir(above) {
                Err(error) if error.kind() != ErrorKind::NotFound => break,

                _ => {}
            }

            path = above;
        }

        Ok(())
    }

    fn failed(&self, path: &str, error: io::Error) -> GeneratedError {
        GeneratedError::File { path: self.shown.join(path), error }
    }
}

impl<'t> Around<'t> {
    fn new(targets: &'t [Description], projects: &[PathBuf], place: &Path) -> Self {
        let around = place.ancestors().map(Path::to_owned);
        let projects: Vec<_> = projects.iter().cloned().chain(around).collect();
        let homes: Vec<_> = folders::home().into_iter().collect();

        let live = targets.iter().flat_map(|target| &target.places).flat_map(|location| {
            let folders = match location.scope {
                Scope::Project => &projects,
                Scope::Home => &homes,
            };

            folders.iter().flat_map(|folder| Live::at(folder, location))
        });

        Self { targets, live: live.collect() }
    }

    /// Makes sure that no target reads a file at once.
    fn look(&self, path: &Path) -> Result<(), GeneratedError> {
        let path = small(path);

        match self.live.iter().find(|live| live.reads(&path)) {
            Some(live) => Err(GeneratedError::Live(live.shown.clone())),
            None => Ok(()),
        }
    }

    /// Whether a target that is installed can have such a file.
    fn can_have(&self, path: &str) -> bool {
        path.split_once('/').is_some_and(|(name, path)| {
            let scopes = [Scope::Project, Scope::Home];
            let target = self.targets.iter().find(|target| target.name == name);

            target.is_some_and(|target| scopes.iter().any(|scope| target.owns(*scope, path)))
        })
    }
}

impl Live {
    /// A place in a folder. A pattern also has the files that are there already, because each can be a link that
    /// leads somewhere else.
    fn at(folder: &Path, location: &Location) -> Vec<Self> {
        let shown = folder.join(&location.path);

        let Some(names) = location.pattern() else {
            return vec![Self { path: small(&led_to(&shown)), pattern: None, shown }];
        };

        let folder = folder.join(names.folder);

        let small_names = Location { scope: location.scope, path: location.path.to_lowercase() };

        let place = Self { path: small(&led_to(&folder)), pattern: Some(small_names), shown };

        let links = fs::read_dir(&folder).into_iter().flatten().flatten().filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());

            is_link && place.fits(&name)
        });

        let links = links.map(|entry| {
            let shown = entry.path();

            Self { path: small(&led_to(&shown)), pattern: None, shown }
        });

        let mut found: Vec<_> = links.collect();

        found.push(place);
        found
    }

    fn fits(&self, name: &str) -> bool {
        self.pattern.as_ref().and_then(Location::pattern).is_some_and(|pattern| pattern.fits(name))
    }

    /// Whether a path in small letters is there.
    fn reads(&self, path: &Path) -> bool {
        if self.pattern.is_none() {
            return path.starts_with(&self.path);
        }

        path.parent() == Some(&*self.path)
            && path.file_name().is_some_and(|name| self.fits(&name.to_string_lossy()))
    }
}

fn small(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Lets one Keela build at a time. It is no reason to stop when there is no place for that.
fn lock() -> Result<Option<File>, GeneratedError> {
    let Some(folder) = folders::caches().filter(|folder| folders::make_private(folder).is_ok())
    else {
        return Ok(None);
    };

    match folders::lock(&folder.join("build.lock"), MOST_WAITING) {
        Ok(None) => Err(GeneratedError::Busy),
        Ok(file) => Ok(file),
        Err(_) => Ok(None),
    }
}

impl Entry {
    fn again(&self) -> Self {
        Self { path: self.path.clone(), sha256: self.sha256.clone() }
    }
}

/// Where a path leads. The end of a link can be a file that is yet to be made. Nobody reads a place that cannot
/// be found, so that one stays as it is.
fn led_to(path: &Path) -> PathBuf {
    let next = || {
        let end = fs::read_link(path).ok()?;

        resolved(&path.parent()?.join(end)).ok()
    };

    resolved(path).ok().or_else(next).unwrap_or_else(|| path.to_owned())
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

        // A link that leads nowhere is there, and could lead somewhere once its end is made. A folder that is there by now
        // is one that another build just made.
        if fs::symlink_metadata(there).is_ok_and(|found| found.is_symlink()) {
            return Err(failed(io::Error::other("a link in it leads nowhere")));
        }

        let Some(Component::Normal(name)) = there.components().next_back() else {
            return Err(GeneratedError::Unclear(path.to_owned()));
        };

        missing.push(name.to_owned());
        there = there.parent().unwrap_or(there);
    }
}
