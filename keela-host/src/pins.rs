//! The checksums of imported repositories, in a file that belongs to the project.
//!
//! It is shared with the source. So whoever gets a project gets the same files from its imports, or an
//! error.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::imports::Place;
use crate::targets::{is_checksum, read_up_to};

/// The name of the file, beside the main file of a project.
pub const LOCK_FILE: &str = "keela.lock";

/// The version of the file. It changes when an older Keela would misread it, and when a checksum is about
/// something else.
const VERSION: u32 = 1;

/// More than any project has.
const MOST_BYTES: u64 = 4_000_000;

/// The checksums that a project knows.
#[derive(Debug, Clone)]
pub struct Pins {
    path: PathBuf,
    imports: Vec<Pin>,
}

/// What a repository has at one commit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    git: String,
    revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    sha256: String,
}

impl Pin {
    fn place(&self) -> Place<'_> {
        Place { git: &self.git, revision: &self.revision, folder: self.folder.as_deref() }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    version: u32,
    imports: Vec<Pin>,
}

#[derive(Debug, thiserror::Error)]
pub enum PinsError {
    #[error("{} cannot be read: {error}", path.display())]
    File { path: PathBuf, error: io::Error },
    #[error("{} is damaged", .0.display())]
    Damaged(PathBuf),
    #[error("{} comes from a later Keela", .0.display())]
    Later(PathBuf),
    #[error("{} is a link, which can lead out of the project", .0.display())]
    Link(PathBuf),
}

impl PinsError {
    /// What somebody can do, with the command that writes the file anew.
    pub fn help(&self, again: &str) -> String {
        match self {
            Self::File { .. } => "Look whether you may open it".to_owned(),

            Self::Damaged(_) => {
                format!("Take the version of it that worked last, or remove it and run `{again}`")
            }

            Self::Later(_) => "Update Keela".to_owned(),

            Self::Link(_) => {
                format!("Put the file itself there, or remove the link and run `{again}`")
            }
        }
    }
}

impl Pins {
    /// Reads the file of a folder. Without one, nothing is known yet.
    ///
    /// # Errors
    ///
    /// Fails when it is there and says nothing that can be trusted.
    pub fn read(folder: &Path) -> Result<Self, PinsError> {
        #[derive(Deserialize)]
        struct Versioned {
            version: u32,
        }

        let path = folder.join(LOCK_FILE);
        let damaged = || PinsError::Damaged(path.clone());

        // It would be written through to where it leads, also when nothing is there.
        if path.is_symlink() {
            return Err(PinsError::Link(path));
        }

        let text = match read_up_to(&path, MOST_BYTES) {
            Ok(text) => text.ok_or_else(damaged)?,

            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(Self { path, imports: Vec::new() });
            }

            Err(error) => return Err(PinsError::File { path, error }),
        };

        let Versioned { version } = serde_json::from_slice(&text).map_err(|_| damaged())?;

        if version > VERSION {
            return Err(PinsError::Later(path));
        }

        let Written { mut imports, .. } = serde_json::from_slice(&text).map_err(|_| damaged())?;

        imports.sort();

        // Two that differ can come from two branches that were put together.
        let is_twice = imports.windows(2).any(|pins| pins[0].place() == pins[1].place());

        if is_twice || !imports.iter().all(|pin| is_checksum(&pin.sha256)) {
            return Err(damaged());
        }

        Ok(Self { path, imports })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The checksum of what is in a place, if it is known.
    pub fn find(&self, place: Place<'_>) -> Option<&str> {
        let mut pins = self.imports.iter();

        pins.find(|pin| pin.place() == place).map(|pin| pin.sha256.as_str())
    }

    /// Adds a checksum. One that is known already stays, because only a person may give it up.
    pub fn add(&mut self, place: Place<'_>, sha256: &str) {
        if self.find(place).is_some() {
            return;
        }

        self.imports.push(Pin {
            git: place.git.to_owned(),
            revision: place.revision.to_owned(),
            folder: place.folder.map(str::to_owned),
            sha256: sha256.to_owned(),
        });

        self.imports.sort();
    }

    /// The file as it should be, in an order that makes a small difference in version control.
    pub fn text(&self) -> String {
        let written = Written { version: VERSION, imports: self.imports.clone() };
        let text = serde_json::to_string_pretty(&written).expect("it has only text and a number");

        text + "\n"
    }
}
