//! Remembers what Keela wrote where an agent reads it, so that it changes and removes only that.
//!
//! The record is in the folder of the user and not in a project. So nobody gets one with a project of
//! somebody else, which could claim files that Keela never wrote.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keela_target::{Format, is_inside, is_name};
use serde::{Deserialize, Serialize};

use crate::folders;
use crate::targets::{checksum, is_checksum, read_up_to, write_whole};

/// The version of the record. It has nothing to do with the versions of the language and the protocol.
pub const STATE: u32 = 1;

/// Far more than a setup has, so a broken record cannot fill the memory.
const MOST_BYTES: u64 = 16_000_000;

/// The same as for the entries that a plugin may propose, with room for a long name each.
const MOST_NAMES: usize = 32;

const MOST_WAITING: Duration = Duration::from_secs(10);

/// How many random bytes the salt has.
const SALT_BYTES: usize = 32;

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
}

/// Where it is, below the folder of a project or a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Part {
    /// A whole file.
    File { path: String },
    /// The text between the marks of Keela for a name.
    Section { path: String, name: String, is_new: bool },
    /// The value at a key. `made` tells how much around it is of Keela, and `is_new` whether the file is.
    Entry { path: String, format: Format, key: Vec<String>, made: usize, is_new: bool },
    /// An item of the list at a key.
    Item { path: String, format: Format, key: Vec<String>, made: usize, is_new: bool },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    /// The folder that it is about.
    root: String,
    /// Makes the checksums of two people different, so that nobody finds a short secret in a list.
    salt: String,
    owned: Vec<Owned>,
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
        let folder = folders::data().ok_or(OwnershipError::Homeless)?;

        Self::open_in(&folder.join("state"), root)
    }

    /// The same in another folder than the one of the user.
    ///
    /// # Errors
    ///
    /// Fails like [`Ownership::open`].
    pub fn open_in(folder: &Path, root: &Path) -> Result<Self, OwnershipError> {
        let failed = |path: &Path, error| OwnershipError::File { path: path.to_owned(), error };

        // One folder has one record, whichever way leads to it.
        let real = crate::permissions::real(root).map_err(|error| failed(root, error))?;
        let name = real.to_str().ok_or_else(|| OwnershipError::Unnamed(real.clone()))?;
        let path = folder.join(format!("{}.json", checksum(name.as_bytes())));

        folders::make_private(folder).map_err(|error| failed(folder, error))?;

        if !folders::is_private(folder) {
            let error = io::Error::other("others can write there. Close it for them");

            return Err(failed(folder, error));
        }

        let lock = folders::lock(&path.with_extension("lock"), MOST_WAITING)
            .map_err(|error| failed(&path, error))?
            .ok_or(OwnershipError::Busy)?;

        let record = match read_up_to(&path, MOST_BYTES) {
            Ok(Some(text)) => read(&text, name).map_err(|wrong| match wrong {
                Wrong::Version(version) => OwnershipError::Version { path: path.clone(), version },
                Wrong::Damaged => OwnershipError::Damaged(path.clone()),
            })?,

            Ok(None) => return Err(OwnershipError::Damaged(path)),

            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Record::new(name).map_err(|error| failed(&path, error))?
            }

            Err(error) => return Err(failed(&path, error)),
        };

        Ok(Self { path, record, _lock: lock })
    }

    pub fn owned(&self) -> &[Owned] {
        &self.record.owned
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
    pub fn remember(&mut self, owned: Vec<Owned>) -> Result<(), OwnershipError> {
        let failed = |error| OwnershipError::File { path: self.path.clone(), error };

        if owned.is_empty() {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(error)),

                _ => {}
            }
        } else {
            let record = Record {
                version: STATE,
                root: self.record.root.clone(),
                salt: self.record.salt.clone(),
                owned: owned.clone(),
            };

            // One that nobody could read again must not take the place of a good one.
            if !record.is_sound() {
                return Err(failed(io::Error::other("this Keela made a mistake in what it owns")));
            }

            let mut text =
                serde_json::to_vec_pretty(&record).map_err(|error| failed(error.into()))?;

            text.push(b'\n');
            write_whole(&self.path, &text, false).map_err(failed)?;
        }

        self.record.owned = owned;

        Ok(())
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

    fn is_sound(&self) -> bool {
        let is_key = |key: &[String], most: usize, made: usize| {
            !key.is_empty() && key.len() <= MOST_NAMES && made <= most
        };

        is_inside(self.path())
            && match self {
                Self::File { .. } => true,
                Self::Section { name, .. } => is_name(name),

                Self::Entry { key, made, .. } => {
                    is_key(key, key.len() - usize::from(!key.is_empty()), *made)
                }

                // The list is around an item, too.
                Self::Item { key, made, .. } => is_key(key, key.len(), *made),
            }
    }

    /// What nothing else can have at the same time. Large and small letters can be one file.
    fn place(&self) -> Option<(String, &[String])> {
        match self {
            Self::File { path } => Some((path.to_ascii_lowercase(), &[])),

            Self::Section { path, name, .. } => {
                Some((format!("{}#{name}", path.to_ascii_lowercase()), &[]))
            }

            Self::Entry { path, key, .. } => Some((path.to_ascii_lowercase(), key)),
            Self::Item { .. } => None,
        }
    }
}

impl Record {
    fn new(root: &str) -> io::Result<Self> {
        let mut salt = [0; SALT_BYTES];

        getrandom::fill(&mut salt).map_err(io::Error::other)?;

        Ok(Self { version: STATE, root: root.to_owned(), salt: checksum(&salt), owned: Vec::new() })
    }

    /// Whether everything in it could have been written by this Keela.
    fn is_sound(&self) -> bool {
        let mut places = BTreeSet::new();
        let mut files = BTreeSet::new();
        let mut shared = BTreeSet::new();

        is_checksum(&self.salt)
            && self.owned.iter().all(|owned| {
                let path = owned.part.path().to_ascii_lowercase();

                match owned.part {
                    Part::File { .. } => files.insert(path),
                    _ => shared.insert(path),
                };

                owned.part.is_sound()
                    && is_name(&owned.target)
                    && !owned.source.is_empty()
                    && matches!(owned.prints.len(), 1 | 2)
                    && owned.prints.iter().all(|print| is_checksum(print))
                    && owned.part.place().is_none_or(|place| places.insert(place))
            })
            && files.is_disjoint(&shared)
    }
}

enum Wrong {
    Version(u64),
    Damaged,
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
