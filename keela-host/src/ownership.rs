//! Remembers what Keela wrote where an agent reads it, so that it changes and removes only that.
//!
//! The record is in the folder of the user and not in a project. So nobody gets one with a project of
//! somebody else, which could claim files that Keela never wrote.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keela_target::{Ability, DEEPEST, Format, Undo, is_in, is_inside, is_name, is_variable};

use serde::{Deserialize, Serialize};

use crate::apply::Copy;
use crate::elsewhere::{Folders, Seen, is_file_itself, real_path};
use crate::folders;
use crate::targets::{checksum, is_checksum, read_up_to, write_whole};

/// The version of the record. It has nothing to do with the versions of the language and the protocol.
pub const STATE: u32 = 1;

/// Far more than a setup has, so a broken record cannot fill the memory.
const MOST_BYTES: u64 = 16_000_000;

/// A change can have several large files, each before and after.
const MOST_COPY_BYTES: u64 = 256_000_000;

const MOST_WAITING: Duration = Duration::from_secs(10);

/// How many random bytes the salt has.
const SALT_BYTES: usize = 32;

const NOT_PRIVATE: &str =
    "it has to belong to you, and nobody else may open it. Close it with `chmod 700`";

#[derive(Debug, thiserror::Error)]
pub enum OwnershipError {
    #[error(
        "nobody knows your folder for data, where Keela remembers what it wrote. Set `HOME` to your folder"
    )]
    Homeless,
    #[error("another Keela changes files right now. Try again once it is done")]
    Busy,
    #[error("{} is of version {version}, and this Keela knows version {STATE}. Use the Keela that wrote it, or a later one", .path.display())]
    Version { path: PathBuf, version: u64 },
    #[error("{} is damaged, so Keela does not know what it wrote. Nothing was changed. Move that file away, and Keela treats everything that is there as yours", .0.display())]
    Damaged(PathBuf),
    #[error("{} has a name that Keela cannot write down. Rename the folder, with letters that Unicode has", .0.display())]
    Unnamed(PathBuf),
    #[error(
        "the setup {setup} has something in {folder}. Take it away with `keela remove --home`, change the folder, and apply the setup again"
    )]
    Inhabited { folder: String, setup: String },
    #[error(
        "the setup {setup} has {path}, and it is not in that folder. Put {} back, with a new folder when it is gone for \
         good, and take the setup away with `keela remove --home`. When you moved the folder, move all of it",
        .old.display()
    )]
    LeftBehind { path: String, setup: String, old: PathBuf },
    #[error(
        "Keela has {one} and {other}, and both would be the same file then. Put the folder back, take one of them away \
         with `keela remove --home`, and then name the folder"
    )]
    Same { one: String, other: String },
    #[error("cannot use {}: {error}", .path.display())]
    File { path: PathBuf, error: io::Error },
}

/// One thing that Keela wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owned {
    /// Who it is for, such as `krabb`.
    pub target: String,
    /// The source of the setup, by its whole path. Several can be in one place.
    pub source: String,
    pub part: Part,
    /// Its salted checksum. While Keela changes it, also the one that it will have.
    pub prints: BTreeSet<String>,
    /// The other targets of the same setup that need exactly this, too. It stays until none does.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub shared_with: BTreeSet<String>,
    /// The keys inside of an entry that lead to a value with a secret, or to the list around one. Neither the
    /// value nor its checksum is here. Without this, a secret can be anywhere in it.
    #[serde(default = "everywhere")]
    pub secrets: BTreeSet<Vec<String>>,
}

fn everywhere() -> BTreeSet<Vec<String>> {
    BTreeSet::from([Vec::new()])
}

/// Where it is, below the folder of a project or a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Part {
    /// A whole file.
    File { path: String },
    /// The text between the marks of Keela for a name.
    Section { path: String, name: String },
    /// The value at a key.
    Entry { path: String, format: Format, key: Vec<String> },
    /// An item of the list at a key.
    Item { path: String, format: Format, key: Vec<String> },
}

/// A table, a list, or a file that was not there before Keela needed it. It goes away with the last
/// thing in it. When somebody else puts something there, it is theirs from then on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    pub path: String,
    /// Empty for the whole file.
    pub key: Vec<String>,
}

/// What a setup lets a target do, so that a plan can say what is new and what goes away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Able {
    pub target: String,
    pub source: String,
    pub ability: Ability,
    /// Whether somebody agreed to it while an edit held up a part, which can be the one that brings it. The
    /// question comes again when it could come.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_waiting: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    /// The folder that it is about.
    root: String,
    /// Makes the checksums of two people different, so that nobody finds a short secret in a list.
    salt: String,
    owned: Vec<Owned>,
    made: BTreeSet<Made>,
    able: Vec<Able>,
    /// The folders that Keela made for its files. Each goes away when it is empty and not needed.
    folders: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    unended: Unended,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    locks: Locks,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    undone: Vec<Undone>,
    /// The secrets of the setups here. One that its setup has no more stays as long as an edit could have it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    secrets: BTreeSet<Known>,
    /// The folders of the home that are really somewhere else, as its person said.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    elsewhere: Folders,
}

/// The files whose last line had no end before Keela wrote behind it, each with the salted checksum of all of it
/// as it was. A single line could be a short secret that somebody finds by trying, and the whole file is not.
pub type Unended = BTreeMap<String, String>;

/// The files that agents change, too, each with the ones that they lock for that, by their targets. A setup can go when its
/// plugin is no longer there to say it.
pub type Locks = BTreeMap<String, BTreeMap<String, String>>;

/// What takes a command of a person back once a target has its file no more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undone {
    pub target: String,
    pub undo: Undo,
}

/// The name of a secret of a setup, and never its value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    /// The setup that has or had it.
    pub source: String,
    pub name: String,
    /// Whether Keela wrote its value into a file, and not only its name.
    pub is_written: bool,
}

/// What Keela remembers about the files next to what it owns in them.
#[derive(Debug, Default, Clone)]
pub struct Beside {
    pub unended: Unended,
    pub locks: Locks,
    pub undone: Vec<Undone>,
    pub secrets: BTreeSet<Known>,
}

/// What Keela owns in one folder. No other Keela can change anything there until this is dropped.
#[derive(Debug)]
pub struct Ownership {
    path: PathBuf,
    record: Record,
    _lock: File,
}

impl Ownership {
    /// Opens the record for the folder of a project, or for the home of the user.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be read, is damaged, or is of a version that this Keela does not know.
    pub fn open(root: &Path) -> Result<Self, OwnershipError> {
        Self::open_in(&Self::usual().ok_or(OwnershipError::Homeless)?, root)
    }

    /// The folders of `root` that are somewhere else, for somebody who only reads. It waits for nobody and makes nothing.
    ///
    /// # Errors
    ///
    /// Fails like [`Ownership::open`].
    pub fn only_elsewhere(root: &Path) -> Result<Folders, OwnershipError> {
        let folder = Self::usual().ok_or(OwnershipError::Homeless)?;
        let failed = |path: &Path, error| OwnershipError::File { path: path.to_owned(), error };
        let (name, path) = record_of(&folder, root)?;

        let text = match read_up_to(&path, MOST_BYTES) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Folders::new()),
            Err(error) => return Err(failed(&path, error)),
            Ok(text) => text.unwrap_or_default(),
        };

        if !folders::is_private(&folder) {
            return Err(failed(&folder, io::Error::other(NOT_PRIVATE)));
        }

        read(&text, &name).map(|record| record.elsewhere).map_err(|wrong| wrong.at(path))
    }

    /// Where the records of this user are.
    pub(crate) fn usual() -> Option<PathBuf> {
        folders::data().map(|folder| folder.join("state"))
    }

    /// The same in another folder than the one of the user.
    ///
    /// # Errors
    ///
    /// Fails like [`Ownership::open`].
    pub fn open_in(folder: &Path, root: &Path) -> Result<Self, OwnershipError> {
        let failed = |path: &Path, error| OwnershipError::File { path: path.to_owned(), error };

        let (name, path) = record_of(folder, root)?;

        folders::make_private(folder).map_err(|error| failed(folder, error))?;

        if !folders::is_private(folder) {
            return Err(failed(folder, io::Error::other(NOT_PRIVATE)));
        }

        let lock = folders::lock(&path.with_extension("lock"), MOST_WAITING)
            .map_err(|error| failed(&path, error))?
            .ok_or(OwnershipError::Busy)?;

        // A Keela that was stopped while it wrote can leave a part behind, also one with secrets.
        remove_parts(folder, &path);

        let record = match read_up_to(&path, MOST_BYTES) {
            Ok(Some(text)) => read(&text, &name).map_err(|wrong| wrong.at(path.clone()))?,

            Ok(None) => return Err(OwnershipError::Damaged(path)),

            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let key = folder.join("key");
                let salt = salt_for(&key, &name).map_err(|error| failed(&key, error))?;

                Record::new(&name, salt)
            }

            Err(error) => return Err(failed(&path, error)),
        };

        Ok(Self { path, record, _lock: lock })
    }

    pub fn owned(&self) -> &[Owned] {
        &self.record.owned
    }

    /// What Keela made around them.
    pub fn made(&self) -> &BTreeSet<Made> {
        &self.record.made
    }

    /// What the setups let their targets do.
    pub fn able(&self) -> &[Able] {
        &self.record.able
    }

    /// What else it knows about the files.
    pub fn beside(&self) -> Beside {
        let Record { unended, locks, undone, secrets, .. } = &self.record;

        Beside {
            unended: unended.clone(),
            locks: locks.clone(),
            undone: undone.clone(),
            secrets: secrets.clone(),
        }
    }

    /// The folders that are really somewhere else.
    pub fn elsewhere(&self) -> &Folders {
        &self.record.elsewhere
    }

    /// Notes where a folder really is, or with nothing, that it is in its usual place again. Gives what was noted before.
    ///
    /// # Errors
    ///
    /// Fails when Keela has something in that folder, because nobody would find it again. It is fine once each file is in
    /// the new place and not in the old one, because then its person moved the folder.
    pub fn place(
        &mut self,
        usual: &str,
        real: Option<String>,
    ) -> Result<Option<String>, OwnershipError> {
        let root = Path::new(&self.record.root);
        let before = &self.record.elsewhere;
        let mut elsewhere = before.clone();

        let old = match real {
            Some(real) => elsewhere.insert(usual.to_owned(), real),
            None => elsewhere.remove(usual),
        };

        // A folder inside of this one can have a place of its own, and stays there.
        for owned in &self.record.owned {
            let path = owned.part.path();
            let (from, to) = (real_path(root, before, path), real_path(root, &elsewhere, path));

            if from == to {
                continue;
            }

            if is_file_itself(&from) {
                return Err(OwnershipError::Inhabited {
                    folder: usual.to_owned(),
                    setup: owned.source.clone(),
                });
            }

            if !to.is_file() {
                return Err(OwnershipError::LeftBehind {
                    path: path.to_owned(),
                    setup: owned.source.clone(),
                    old: real_path(root, before, usual),
                });
            }
        }

        let mut seen = Seen::default();

        for owned in &self.record.owned {
            let path = owned.part.path();

            if let Some(other) = seen.note(root, &elsewhere, path) {
                return Err(OwnershipError::Same { one: other, other: path.to_owned() });
            }
        }

        self.commit(Next(Record { elsewhere, ..self.record.clone() }))?;

        Ok(old)
    }

    /// Whether all of this could be written down together.
    pub(crate) fn is_possible(owned: &[Owned], made: &BTreeSet<Made>, able: &[Able]) -> bool {
        is_together(owned) && is_around(owned, made) && is_of(owned, able)
    }

    /// What every checksum here begins with.
    pub fn salt(&self) -> &str {
        &self.record.salt
    }

    /// Writes down what Keela owns from now on. Nothing at all leaves no record.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written. What was there before is then still there.
    pub fn remember(
        &mut self,
        owned: Vec<Owned>,
        made: BTreeSet<Made>,
        able: Vec<Able>,
    ) -> Result<(), OwnershipError> {
        let next = self.next(owned, made, able, self.beside(), &[])?;

        self.commit(next)
    }

    /// The record as it will be. `folders` are the ones that have to be made for it.
    pub(crate) fn next(
        &self,
        owned: Vec<Owned>,
        made: BTreeSet<Made>,
        able: Vec<Able>,
        beside: Beside,
        folders: &[String],
    ) -> Result<Next, OwnershipError> {
        let Beside { mut unended, mut locks, mut undone, secrets } = beside;

        unended.retain(|path, _| is_shared(&owned, path));
        undone.retain(|one| is_owned_by(&owned, &one.undo.of, &one.target));

        locks.retain(|path, locks| {
            locks.retain(|target, _| is_owned_by(&owned, path, target));
            !locks.is_empty()
        });

        let is_needed = |folder: &&String| owned.iter().any(|one| is_in(one.part.path(), folder));
        let folders =
            self.record.folders.iter().chain(folders).filter(is_needed).cloned().collect();

        let record = Record {
            version: STATE,
            root: self.record.root.clone(),
            salt: self.record.salt.clone(),
            owned,
            made,
            able,
            folders,
            unended,
            locks,
            undone,
            secrets,
            elsewhere: self.record.elsewhere.clone(),
        };

        // One that nobody could read again must not take the place of a good one.
        if record.is_sound() {
            Ok(Next(record))
        } else {
            Err(self.failed(io::Error::other("this Keela made a mistake in what it owns")))
        }
    }

    /// The folders that Keela made and that it needs no more, from the outside in.
    pub(crate) fn unneeded(&self, next: &Next) -> Vec<String> {
        self.record.folders.difference(&next.0.folders).cloned().collect()
    }

    pub(crate) fn commit(&mut self, Next(record): Next) -> Result<(), OwnershipError> {
        if record.owned.is_empty() && record.elsewhere.is_empty() {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(self.failed(error));
                }

                _ => {}
            }
        } else {
            let text = record.text().map_err(|error| self.failed(error))?;

            if text.len() as u64 > MOST_BYTES {
                let error = io::Error::other("it would be too large. Use smaller setups");

                return Err(self.failed(error));
            }

            write_whole(&self.path, &text, false).map_err(|error| self.failed(error))?;
        }

        self.record = record;

        Ok(())
    }

    /// The checksum of the record as it is.
    pub(crate) fn print(&self) -> Result<String, OwnershipError> {
        self.record.text().map(|text| checksum(&text)).map_err(|error| self.failed(error))
    }

    /// The files that a change began with, when it did not come to its end.
    pub(crate) fn copy(&self) -> Result<Option<Copy>, OwnershipError> {
        let path = self.copy_path();
        let failed = |error| OwnershipError::File { path: path.clone(), error };

        let text = match read_up_to(&path, MOST_COPY_BYTES) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            text => text.map_err(failed)?.unwrap_or_default(),
        };

        let copy: Option<Copy> = serde_json::from_slice(&text).ok();

        match copy.filter(Copy::is_sound) {
            Some(copy) => Ok(Some(copy)),

            None => Err(failed(io::Error::other(
                "it has the files from before an interrupted change, and is damaged. Look at your files, \
                 and then delete it",
            ))),
        }
    }

    /// Whether a change did not come to its end.
    pub fn is_interrupted(&self) -> bool {
        self.copy_path().exists()
    }

    pub(crate) fn copy_path(&self) -> PathBuf {
        self.path.with_extension("copy")
    }

    pub(crate) fn keep(&self, copy: &Copy) -> Result<(), OwnershipError> {
        let text = serde_json::to_vec(copy).map_err(|error| self.failed(error.into()))?;

        if text.len() as u64 > MOST_COPY_BYTES {
            return Err(self.failed(io::Error::other("the files are too large to keep a copy")));
        }

        write_whole(&self.copy_path(), &text, false).map_err(|error| self.failed(error))
    }

    pub(crate) fn forget_copy(&self) -> Result<(), OwnershipError> {
        fs::remove_file(self.copy_path())
            .map_err(|error| OwnershipError::File { path: self.copy_path(), error })
    }

    fn failed(&self, error: io::Error) -> OwnershipError {
        OwnershipError::File { path: self.path.clone(), error }
    }
}

/// A record that is not written down yet.
pub(crate) struct Next(Record);

impl Next {
    /// The checksum that the record will have.
    pub(crate) fn print(&self) -> Result<String, OwnershipError> {
        let failed = |error| OwnershipError::File { path: PathBuf::from("the record"), error };

        self.0.text().map(|text| checksum(&text)).map_err(failed)
    }
}

impl Part {
    pub fn path(&self) -> &str {
        match self {
            Self::File { path }
            | Self::Section { path, .. }
            | Self::Entry { path, .. }
            | Self::Item { path, .. } => path,
        }
    }

    /// How somebody names it who wants to overwrite it. Several items of one list share a name.
    pub fn name(&self) -> String {
        match self {
            Self::File { path } => path.clone(),
            Self::Section { path, name } => format!("{path}:{name}"),

            Self::Entry { path, key, .. } | Self::Item { path, key, .. } => {
                format!("{path}:{}", key.join("."))
            }
        }
    }

    fn is_sound(&self) -> bool {
        is_inside(self.path())
            && match self {
                Self::File { .. } => true,
                Self::Section { name, .. } => is_name(name),
                Self::Entry { key, .. } | Self::Item { key, .. } => !key.is_empty() && is_key(key),
            }
    }
}

fn is_key(key: &[String]) -> bool {
    let is_name = |name: &String| !name.is_empty() && !name.contains(char::is_control);

    key.len() <= DEEPEST && key.iter().all(is_name)
}

/// How a file is changed. Each has only one way.
#[derive(PartialEq, Eq, Clone, Copy)]
enum Way {
    Section,
    Shared(Format),
}

/// Whether nothing in a record is in the way of something else in it.
fn is_together(owned: &[Owned]) -> bool {
    let mut files = BTreeSet::new();
    let mut ways = HashMap::new();
    let mut sections = HashSet::new();
    let mut entries = HashSet::new();
    let mut lists = HashSet::new();

    let is_apart = owned.iter().all(|owned| {
        // Large and small letters can be one file.
        let path = owned.part.path().to_ascii_lowercase();

        let (way, is_new) = match &owned.part {
            Part::File { .. } => return files.insert(path),
            Part::Section { name, .. } => (Way::Section, sections.insert((path.clone(), name))),

            Part::Entry { format, key, .. } => {
                (Way::Shared(*format), entries.insert((path.clone(), key.as_slice())))
            }

            Part::Item { format, key, .. } => {
                lists.insert((path.clone(), key.as_slice()));

                (Way::Shared(*format), true)
            }
        };

        is_new && *ways.entry(path).or_insert(way) == way
    });

    let is_file = |path: &str| files.contains(path) || ways.contains_key(path);

    let is_below = |path: &String| path.match_indices('/').any(|(end, _)| is_file(&path[..end]));

    // One entry inside of another, or inside of a list, would change with it.
    let is_within = |(path, key): &(String, &[String])| {
        (1..key.len()).any(|end| {
            let above = (path.clone(), &key[..end]);

            entries.contains(&above) || lists.contains(&above)
        })
    };

    is_apart
        && !files.iter().any(|path| ways.contains_key(path))
        && !files.iter().chain(ways.keys()).any(is_below)
        && !entries.iter().chain(&lists).any(is_within)
        && entries.is_disjoint(&lists)
}

/// Whether everything that Keela made is around something that it owns.
fn is_around(owned: &[Owned], made: &BTreeSet<Made>) -> bool {
    let mut around = HashSet::new();

    for owned in owned {
        let (key, most) = match &owned.part {
            Part::File { .. } => continue,
            Part::Section { .. } => (&[][..], 1),
            Part::Entry { key, .. } => (key.as_slice(), key.len()),
            Part::Item { key, .. } => (key.as_slice(), key.len() + 1),
        };

        around.extend((0..most).map(|end| (owned.part.path(), &key[..end])));
    }

    made.iter().all(|made| around.contains(&(made.path.as_str(), made.key.as_slice())))
}

/// Whether a target has a part of a file.
pub(crate) fn is_owned_by(owned: &[Owned], path: &str, target: &str) -> bool {
    owned.iter().any(|one| {
        one.part.path() == path && (one.target == target || one.shared_with.contains(target))
    })
}

/// Whether Keela has a part of a file, and not the whole of it.
fn is_shared(owned: &[Owned], path: &str) -> bool {
    owned.iter().any(|one| one.part.path() == path && !matches!(one.part, Part::File { .. }))
}

/// The name and the file of the record of a folder. It has one, whichever way leads to it.
fn record_of(folder: &Path, root: &Path) -> Result<(String, PathBuf), OwnershipError> {
    let real = crate::permissions::real(root)
        .map_err(|error| OwnershipError::File { path: root.to_owned(), error })?;

    let name = real.to_str().ok_or_else(|| OwnershipError::Unnamed(real.clone()))?;
    let path = folder.join(format!("{}.json", checksum(name.as_bytes())));

    Ok((name.to_owned(), path))
}

/// Removes the incomplete files of one record. Nobody writes one as long as its lock is held.
fn remove_parts(folder: &Path, record: &Path) {
    let name = record.file_stem().unwrap_or_default().to_string_lossy().into_owned();

    let files = fs::read_dir(folder).into_iter().flatten().flatten();

    for file in files {
        let file_name = file.file_name().to_string_lossy().into_owned();
        let rest = file_name.strip_prefix(&name);

        if rest.is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".part")) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// The salt for the record of a folder, from a random key that each user has once. So it is the same before
/// something is written down, and a plan can be compared with a later one.
pub(crate) fn salt_for(path: &Path, root: &str) -> io::Result<String> {
    let busy = || io::Error::other("another Keela uses it right now. Try again");
    let _lock = folders::lock(&path.with_extension("lock"), MOST_WAITING)?.ok_or_else(busy)?;

    let key = match read_up_to(path, 100) {
        Ok(found) => {
            let key = found.and_then(|key| String::from_utf8(key).ok());

            key.filter(|key| is_checksum(key)).ok_or_else(|| {
                io::Error::other("it is damaged. Delete it, and make the plans again that you kept")
            })?
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut random = [0; SALT_BYTES];

            getrandom::fill(&mut random).map_err(io::Error::other)?;

            let key = checksum(&random);

            write_whole(path, key.as_bytes(), false)?;

            key
        }

        Err(error) => return Err(error),
    };

    Ok(checksum(format!("{key} {root}").as_bytes()))
}

/// Whether everything that a setup lets a target do is there once, and has a part of that setup.
fn is_of(owned: &[Owned], able: &[Able]) -> bool {
    let of = |one| {
        let Owned { target, source, shared_with, .. }: &Owned = one;

        shared_with.iter().chain([target]).map(move |target| (target, source))
    };

    let setups: HashSet<_> = owned.iter().flat_map(of).collect();
    let mut seen = HashSet::new();

    able.iter().all(|Able { target, source, ability, .. }| {
        setups.contains(&(target, source))
            && seen.insert((target, source, ability.kind, &ability.name))
    })
}

impl Record {
    fn new(root: &str, salt: String) -> Self {
        Self {
            version: STATE,
            root: root.to_owned(),
            salt,
            owned: Vec::new(),
            made: BTreeSet::new(),
            able: Vec::new(),
            folders: BTreeSet::new(),
            unended: Unended::new(),
            locks: Locks::new(),
            undone: Vec::new(),
            secrets: BTreeSet::new(),
            elsewhere: Folders::new(),
        }
    }

    fn text(&self) -> io::Result<Vec<u8>> {
        let mut text = serde_json::to_vec_pretty(self)?;

        text.push(b'\n');

        Ok(text)
    }

    /// Whether everything in it could have been written by this Keela.
    fn is_sound(&self) -> bool {
        let is_known = |owned: &Owned| {
            owned.part.is_sound()
                && is_name(&owned.target)
                && owned.shared_with.iter().all(|target| is_name(target))
                && !owned.shared_with.contains(&owned.target)
                && !owned.source.is_empty()
                && matches!(owned.prints.len(), 1 | 2)
                && owned.prints.iter().all(|print| is_checksum(print))
        };

        // One that is not around a part could be a folder of somebody else.
        let is_folder = |folder: &String| {
            is_inside(folder) && self.owned.iter().any(|one| is_in(one.part.path(), folder))
        };

        is_checksum(&self.salt)
            && self.folders.iter().all(is_folder)
            && self.owned.iter().all(is_known)
            && self.unended.keys().all(|path| is_shared(&self.owned, path))
            && self.unended.values().all(|print| is_checksum(print))
            && self.locks.iter().all(|(path, locks)| {
                locks
                    .iter()
                    .all(|(target, lock)| is_owned_by(&self.owned, path, target) && is_inside(lock))
            })
            && self.undone.iter().all(|one| is_owned_by(&self.owned, &one.undo.of, &one.target))
            && self
                .elsewhere
                .iter()
                .all(|(usual, real)| is_inside(usual) && Path::new(real).is_absolute())
            && self.secrets.iter().all(|secret| is_variable(&secret.name))
            && is_around(&self.owned, &self.made)
            && is_of(&self.owned, &self.able)
            && is_together(&self.owned)
    }
}

enum Wrong {
    Version(u64),
    Damaged,
}

impl Wrong {
    fn at(self, path: PathBuf) -> OwnershipError {
        match self {
            Self::Version(version) => OwnershipError::Version { path, version },
            Self::Damaged => OwnershipError::Damaged(path),
        }
    }
}

/// Reads a record, which anybody could have changed.
fn read(text: &[u8], root: &str) -> Result<Record, Wrong> {
    #[derive(Deserialize)]
    struct Version {
        version: u64,
    }

    // First, because everything else can be different in another version.
    let Version { version } = serde_json::from_slice(text).map_err(|_| Wrong::Damaged)?;

    if version != u64::from(STATE) {
        return Err(Wrong::Version(version));
    }

    let record: Record = serde_json::from_slice(text).map_err(|_| Wrong::Damaged)?;

    if record.root == root && record.is_sound() { Ok(record) } else { Err(Wrong::Damaged) }
}
