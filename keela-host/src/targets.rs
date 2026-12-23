//! The target plugins that the user installed.
//!
//! Each one is a copy of its program, whose name is its checksum, and a record of what it said about
//! itself. So nothing changes when the first file does, and checking a setup runs no plugin.

use std::fmt::Write;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use keela_target::Description;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::folders;
use crate::plugins::{Plugin, PluginError};

/// The version of the records. It changes when an older Keela would misread them.
const VERSION: u32 = 1;

/// More than any plugin needs.
const MOST_PROGRAM_BYTES: u64 = 200_000_000;

/// More than the longest description there can be.
const MOST_RECORD_BYTES: u64 = 40_000_000;

const RECORD: &str = "json";

/// How the name of a file ends that is not finished.
const PART: &str = "part";

const LOCK: &str = ".lock";

/// How long another Keela can take, which may ask its user something.
const MOST_WAITING: Duration = Duration::from_secs(10);

const CHECKSUM_DIGITS: usize = 64;

/// The plugins of this user.
#[derive(Debug, Clone)]
pub struct Targets {
    folder: PathBuf,
}

/// A plugin that is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    version: u32,
    pub description: Description,
    /// The file that it came from, for people.
    pub from: String,
    pub sha256: String,
}

/// A program that could become a plugin, and what it is right now.
#[derive(Debug)]
pub struct Candidate {
    program: Vec<u8>,
    from: String,
    pub sha256: String,
}

#[derive(Debug, thiserror::Error)]
pub enum TargetsError {
    #[error("this computer has no folder for the data of programs. Set `HOME`")]
    Homeless,
    #[error("{} is not closed to other people, so what is in there cannot be trusted. {}", .0.display(), how_to_close(.0))]
    Open(PathBuf),
    #[error("cannot use {}: {error}", path.display())]
    File { path: PathBuf, error: io::Error },
    #[error("{} is no plugin: it has more than {MOST_PROGRAM_BYTES} bytes", .0.display())]
    Large(PathBuf),
    #[error("{} is damaged. Run `keela target remove {}`, and install the plugin again", .0.display(), stem(.0))]
    Damaged(PathBuf),
    #[error("a later Keela wrote {}. Update Keela, or run `keela target remove {}`", .0.display(), stem(.0))]
    Later(PathBuf),
    #[error("the plugin for `{0}` is not what you installed any more. Install it again")]
    Changed(String),
    #[error("this program is no plugin for a target: {0}")]
    Plugin(#[from] PluginError),
    #[error("another Keela installs or removes a plugin right now. Try again once it is done")]
    Busy,
    #[error("the plugin for `{0}` stays as it was, because you did not agree")]
    Kept(String),
}

/// The name of a record, and what it says unless something is wrong with it.
type Record = (String, Result<Installed, TargetsError>);

impl Candidate {
    /// Reads a program. What is installed later is exactly this, whatever happens to the file.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be read, or is too large.
    pub fn read(path: &Path) -> Result<Self, TargetsError> {
        let failed = |error| TargetsError::File { path: path.to_owned(), error };
        let whole = path.canonicalize().map_err(failed)?;

        let program = read_up_to(&whole, MOST_PROGRAM_BYTES)
            .map_err(failed)?
            .ok_or_else(|| TargetsError::Large(path.to_owned()))?;

        Ok(Self { sha256: checksum(&program), from: whole.display().to_string(), program })
    }
}

impl Targets {
    /// The ones of this user. Their folder is only made once there is something to keep.
    ///
    /// # Errors
    ///
    /// Fails when nobody knows where that folder would be.
    pub fn open() -> Result<Self, TargetsError> {
        folders::data()
            .map(|data| Self::in_folder(data.join("targets")))
            .ok_or(TargetsError::Homeless)
    }

    pub fn in_folder(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Everything that is installed, in the order of the names.
    ///
    /// # Errors
    ///
    /// Fails when a record cannot be read or trusted, because a setup could need just that one.
    pub fn list(&self) -> Result<Vec<Installed>, TargetsError> {
        if !self.is_there()? {
            return Ok(Vec::new());
        }

        self.records()?.into_iter().map(|(_, installed)| installed).collect()
    }

    /// The plugins that can be used, and what is wrong with the first other one.
    pub fn usable(&self) -> (Vec<Installed>, Option<TargetsError>) {
        let records = match self.is_there() {
            Ok(true) => self.records(),
            Ok(false) => Ok(Vec::new()),
            Err(error) => Err(error),
        };

        let mut usable = Vec::new();
        let mut wrong = None;

        match records {
            Ok(records) => {
                for (_, record) in records {
                    match record {
                        Ok(installed) => usable.push(installed),
                        Err(error) => wrong = wrong.or(Some(error)),
                    }
                }
            }

            Err(error) => wrong = Some(error),
        }

        (usable, wrong)
    }

    /// Every record, also those with something wrong.
    fn records(&self) -> Result<Vec<Record>, TargetsError> {
        let mut found = Vec::new();

        for entry in fs::read_dir(&self.folder).map_err(|error| self.failed(error))? {
            let path = entry.map_err(|error| self.failed(error))?.path();

            if path.extension().is_none_or(|ending| ending != RECORD) || path.is_dir() {
                continue;
            }

            match read_record(&path) {
                // Somebody removed it just now.
                Err(TargetsError::File { error, .. }) if error.kind() == ErrorKind::NotFound => {}

                record => found.push((stem(&path), record)),
            }
        }

        found.sort_by(|(one, _), (other, _)| one.cmp(other));

        Ok(found)
    }

    /// Runs a program for the first time to hear what it is, and keeps it. When there is another one
    /// for the same target, `replaces` decides between the new and the old one, which comes back.
    ///
    /// # Errors
    ///
    /// Fails when the program is no plugin, may not replace another one, or cannot be kept. Everything
    /// is as before then.
    pub fn install(
        &self,
        candidate: &Candidate,
        replaces: impl FnOnce(&Description, &Description) -> bool,
    ) -> Result<(Installed, Option<Installed>), TargetsError> {
        folders::make_private(&self.folder).map_err(|error| self.failed(error))?;
        self.is_there()?;

        let _lock = self.lock()?;
        let installed = self.replace(candidate, replaces);

        // Whatever happened, the programs without a record would stay forever.
        self.clean();

        installed
    }

    fn replace(
        &self,
        candidate: &Candidate,
        replaces: impl FnOnce(&Description, &Description) -> bool,
    ) -> Result<(Installed, Option<Installed>), TargetsError> {
        let program = self.program(&candidate.sha256);

        // Some systems refuse to replace a program that runs right now.
        if !is_same(&program, &candidate.sha256) {
            write_whole(&program, &candidate.program, true)
                .map_err(|error| TargetsError::File { path: program.clone(), error })?;
        }

        let description = Plugin::new(&program, Vec::new()).describe()?;

        let old = match self.records()?.into_iter().find(|(name, _)| *name == description.name) {
            // Nobody can use a damaged one any more.
            None | Some((_, Err(TargetsError::Damaged(_)))) => None,
            Some((_, old)) => Some(old?).filter(|old| old.sha256 != candidate.sha256),
        };

        if let Some(old) = &old
            && !replaces(&description, &old.description)
        {
            return Err(TargetsError::Kept(description.name));
        }

        let installed = Installed {
            version: VERSION,
            from: candidate.from.clone(),
            sha256: candidate.sha256.clone(),
            description,
        };

        let record = self.record(&installed.description.name);
        let failed = |error| TargetsError::File { path: record.clone(), error };
        let text = serde_json::to_vec_pretty(&installed).map_err(|error| failed(error.into()))?;

        write_whole(&record, &text, false).map_err(failed)?;

        Ok((installed, old))
    }

    /// Removes a plugin, also a damaged one, and gives its title. What it wrote for a setup stays.
    ///
    /// # Errors
    ///
    /// Fails when its record cannot be removed.
    pub fn remove(&self, name: &str) -> Result<Option<String>, TargetsError> {
        if !self.is_there()? {
            return Ok(None);
        }

        let _lock = self.lock()?;

        // Only a name that is really there becomes a path.
        let found = self.records()?.into_iter().find(|(found, _)| found == name);

        let Some((_, installed)) = found else {
            return Ok(None);
        };

        let record = self.record(name);

        fs::remove_file(&record).map_err(|error| TargetsError::File { path: record, error })?;
        self.clean();

        Ok(Some(installed.map_or_else(|_| name.to_owned(), |gone| gone.description.title)))
    }

    /// The program of a plugin, once it is certain that it is still the same.
    ///
    /// # Errors
    ///
    /// Fails when it is gone, or somebody changed it.
    pub fn plugin(&self, installed: &Installed) -> Result<Plugin, TargetsError> {
        self.is_there()?;

        let program = self.program(&installed.sha256);

        if is_same(&program, &installed.sha256) {
            Ok(Plugin::new(program, Vec::new()))
        } else {
            Err(TargetsError::Changed(installed.description.name.clone()))
        }
    }

    /// Removes the programs that no record needs, and what nobody finished writing. It is no failure when
    /// something stays. Whoever calls this holds the lock.
    fn clean(&self) {
        let records: Result<Vec<_>, _> = match self.records() {
            Ok(records) => records.into_iter().map(|(_, installed)| installed).collect(),
            Err(error) => Err(error),
        };

        // A record that cannot be read could need any of them.
        let Ok(installed) = records else { return };

        let needed: Vec<_> = installed.iter().map(|one| self.program(&one.sha256)).collect();

        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let ending = path.extension().and_then(|ending| ending.to_str());

            let is_program = ending != Some(RECORD)
                && entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.get(..CHECKSUM_DIGITS))
                    .is_some_and(is_checksum);

            if (is_program || ending == Some(PART)) && !needed.contains(&path) {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Two that change the folder at once would remove what the other one is about to need.
    fn lock(&self) -> Result<File, TargetsError> {
        let path = self.folder.join(LOCK);
        let failed = |error| TargetsError::File { path: path.clone(), error };

        let mut options = File::options();
        let file = options.write(true).create(true).truncate(false).open(&path).map_err(failed)?;

        let until = Instant::now() + MOST_WAITING;

        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::Error(error)) => return Err(failed(error)),

                Err(TryLockError::WouldBlock) if Instant::now() > until => {
                    return Err(TargetsError::Busy);
                }

                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    fn record(&self, name: &str) -> PathBuf {
        // A damaged one can have a name with a dot, which would count as an ending.
        self.folder.join(format!("{name}.{RECORD}"))
    }

    fn program(&self, sha256: &str) -> PathBuf {
        self.folder.join(format!("{sha256}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Whether there is a folder yet. One that is open to others is an error.
    fn is_there(&self) -> Result<bool, TargetsError> {
        match fs::metadata(&self.folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(self.failed(error)),
            Ok(_) if folders::is_private(&self.folder) => Ok(true),
            Ok(_) => Err(TargetsError::Open(self.folder.clone())),
        }
    }

    fn failed(&self, error: io::Error) -> TargetsError {
        TargetsError::File { path: self.folder.clone(), error }
    }
}

/// Reads a record as if somebody else wrote it.
fn read_record(path: &Path) -> Result<Installed, TargetsError> {
    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }

    let damaged = || TargetsError::Damaged(path.to_owned());

    let text = read_up_to(path, MOST_RECORD_BYTES)
        .map_err(|error| TargetsError::File { path: path.to_owned(), error })?
        .ok_or_else(damaged)?;

    let Versioned { version } = serde_json::from_slice(&text).map_err(|_| damaged())?;

    if version > VERSION {
        return Err(TargetsError::Later(path.to_owned()));
    }

    let installed: Installed = serde_json::from_slice(&text).map_err(|_| damaged())?;

    let is_sound = stem(path) == installed.description.name
        && is_checksum(&installed.sha256)
        && installed.description.mistakes().is_empty();

    if is_sound { Ok(installed) } else { Err(damaged()) }
}

/// The name of the target that a record is for.
fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn how_to_close(folder: &Path) -> String {
    if cfg!(unix) {
        format!("It has to be yours. Then run `chmod 700 '{}'`", folder.display())
    } else {
        "It has to be yours alone".to_owned()
    }
}

/// Nothing, when there is more than that.
fn read_up_to(path: &Path, most: u64) -> io::Result<Option<Vec<u8>>> {
    let mut options = File::options();

    options.read(true);

    // A pipe would wait for somebody who writes, even before it shows what it is.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);

    let file = options.open(path)?;

    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is no file"));
    }

    let mut bytes = Vec::new();

    file.take(most + 1).read_to_end(&mut bytes)?;

    Ok((bytes.len() as u64 <= most).then_some(bytes))
}

/// Writes a file that is either there completely or not at all.
fn write_whole(path: &Path, bytes: &[u8], is_program: bool) -> io::Result<()> {
    let part = path.with_extension(format!("{}.{PART}", std::process::id()));

    let mut options = File::options();

    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, if is_program { 0o700 } else { 0o600 });

    #[cfg(not(unix))]
    let _ = is_program;

    let written = options.open(&part).and_then(|mut file| {
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()
    });

    let written = written.and_then(|()| fs::rename(&part, path));

    if written.is_err() {
        let _ = fs::remove_file(&part);
    }

    written
}

fn is_same(program: &Path, sha256: &str) -> bool {
    read_up_to(program, MOST_PROGRAM_BYTES)
        .is_ok_and(|found| found.is_some_and(|found| checksum(&found) == sha256))
}

pub fn checksum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");

        text
    })
}

/// Whether a text is a SHA-256 as Keela writes it.
pub fn is_checksum(text: &str) -> bool {
    text.len() == CHECKSUM_DIGITS
        && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
