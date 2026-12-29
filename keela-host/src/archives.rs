//! Opens what a vendor packed its program into.
//!
//! Its checksum is right, and still nothing in it is trusted: each file stays in the folder that it is opened into, a link
//! or a device is refused, and a small file cannot become an endless one.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use keela_target::{Archive, ONLY, is_inside};
use tar::EntryType;
use zip::ZipArchive;

use crate::downloads::MOST_BYTES;

/// How many files an archive can have, and how much all of them can hold. An agent with its helpers has a few dozen.
const MOST_FILES: usize = 20_000;
const MOST_OPEN_BYTES: u64 = 2 * MOST_BYTES;

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("the archive is damaged: {0}")]
    Damaged(io::Error),
    #[error(
        "the archive has something that is neither a file nor a folder, such as a link, so Keela does not open it"
    )]
    Strange,
    #[error(
        "the archive has a path that leads out of it or that some systems do not know, so Keela does not open it"
    )]
    Outside,
    #[error("the archive has a file twice, so nobody can say which one counts")]
    Twice,
    #[error("the archive has more than {MOST_FILES} files, or more than {} MB in them", MOST_OPEN_BYTES / 1_000_000)]
    Large,
    #[error(
        "the archive has nothing in the folder `{0}`, as its plugin expects. A newer plugin can help"
    )]
    Empty(String),
    #[error(
        "the archive has not everything in one folder, as its plugin expects. A newer plugin can help"
    )]
    Several,
    #[error("cannot write what is in the archive: {0}")]
    Written(io::Error),
}

/// Opens an archive into an empty folder. With `inside`, only what is in that folder of it arrives, without the folder.
///
/// # Errors
///
/// Fails when it is damaged, or has something in it that no program needs. What is in the folder must not be used then.
pub fn open_into(
    archive: &File,
    kind: Archive,
    inside: Option<&str>,
    folder: &Path,
) -> Result<(), ArchiveError> {
    let mut opened =
        Opened { folder, inside, paths: BTreeSet::new(), entries: 0, bytes: 0, top: None };

    match kind {
        Archive::TarGz => opened.tar(archive)?,
        Archive::Zip => opened.zip(archive)?,
    }

    match inside {
        Some(inside) if opened.paths.is_empty() => Err(ArchiveError::Empty(inside.to_owned())),
        _ => Ok(()),
    }
}

struct Opened<'a> {
    folder: &'a Path,
    inside: Option<&'a str>,
    /// The files so far, in small letters, because `A` and `a` are one file on some systems.
    paths: BTreeSet<String>,
    entries: usize,
    bytes: u64,
    /// The one folder at the top, once it was seen.
    top: Option<String>,
}

impl Opened<'_> {
    fn tar(&mut self, archive: &File) -> Result<(), ArchiveError> {
        // What is packed again and again would otherwise run through here for hours, also when nothing of it is kept.
        let whole = GzDecoder::new(BufReader::new(archive)).take(MOST_OPEN_BYTES + 1);
        let mut entries = tar::Archive::new(whole);

        for entry in entries.entries().map_err(ArchiveError::Damaged)? {
            let mut entry = entry.map_err(ArchiveError::Damaged)?;

            let is_folder = match entry.header().entry_type() {
                EntryType::Regular | EntryType::Continuous => false,
                EntryType::Directory => true,
                EntryType::XGlobalHeader => continue,
                _ => return Err(ArchiveError::Strange),
            };

            let path = String::from_utf8(entry.path_bytes().into_owned())
                .map_err(|_| ArchiveError::Outside)?;

            let is_program = entry.header().mode().map_err(ArchiveError::Damaged)? & 0o111 != 0;

            self.take(&path, is_folder, is_program, &mut entry)?;
        }

        Ok(())
    }

    fn zip(&mut self, archive: &File) -> Result<(), ArchiveError> {
        let damaged = |error: zip::result::ZipError| ArchiveError::Damaged(error.into());
        let mut whole = ZipArchive::new(BufReader::new(archive)).map_err(damaged)?;

        for index in 0..whole.len() {
            let mut entry = whole.by_index(index).map_err(damaged)?;

            if !entry.is_dir() && !entry.is_file() {
                return Err(ArchiveError::Strange);
            }

            // Windows has no such bit, and an archive from there does not say it.
            let is_program = entry.unix_mode().is_none_or(|mode| mode & 0o111 != 0);
            let path = entry.name().map_err(damaged)?.into_owned();
            let is_folder = entry.is_dir();

            self.take(&path, is_folder, is_program, &mut entry)?;
        }

        Ok(())
    }

    fn take(
        &mut self,
        path: &str,
        is_folder: bool,
        is_program: bool,
        content: &mut impl Read,
    ) -> Result<(), ArchiveError> {
        self.entries += 1;

        if self.entries > MOST_FILES {
            return Err(ArchiveError::Large);
        }

        let path = path.strip_prefix("./").unwrap_or(path);
        let path = path.strip_suffix('/').unwrap_or(path);

        // The top of the archive itself.
        if is_folder && matches!(path, "" | ".") {
            return Ok(());
        }

        if !is_inside(path) {
            return Err(ArchiveError::Outside);
        }

        let below = match self.inside {
            None => path,

            Some(ONLY) => {
                let (top, below) = path.split_once('/').unwrap_or((path, ""));

                // Whoever has two of them means something else.
                if self.top.get_or_insert_with(|| top.to_owned()) != top
                    || below.is_empty() && !is_folder
                {
                    return Err(ArchiveError::Several);
                }

                below
            }

            Some(inside) => {
                match path.strip_prefix(inside).and_then(|rest| rest.strip_prefix('/')) {
                    Some(below) => below,
                    None => return Ok(()),
                }
            }
        };

        // A folder is made with the first file in it.
        if is_folder {
            return Ok(());
        }

        if !self.paths.insert(below.to_ascii_lowercase()) {
            return Err(ArchiveError::Twice);
        }

        self.write(&self.folder.join(below), is_program, content)
    }

    fn write(
        &mut self,
        path: &Path,
        is_program: bool,
        content: &mut impl Read,
    ) -> Result<(), ArchiveError> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(ArchiveError::Written)?;
        }

        let mut options = OpenOptions::new();

        options.write(true).create_new(true);

        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(
            &mut options,
            if is_program { 0o755 } else { 0o644 },
        );

        #[cfg(not(unix))]
        let _ = is_program;

        let mut file = options.open(path).map_err(ArchiveError::Written)?;
        let left = MOST_OPEN_BYTES - self.bytes;

        self.bytes += copy(&mut content.take(left + 1), &mut file)?;

        if self.bytes > MOST_OPEN_BYTES {
            return Err(ArchiveError::Large);
        }

        file.sync_all().map_err(ArchiveError::Written)
    }
}

/// Like the one of the system, but it says which side failed.
fn copy(from: &mut impl Read, to: &mut File) -> Result<u64, ArchiveError> {
    let mut piece = vec![0; 128 * 1024];
    let mut done = 0;

    loop {
        let read = from.read(&mut piece).map_err(ArchiveError::Damaged)?;

        if read == 0 {
            return Ok(done);
        }

        io::Write::write_all(to, &piece[..read]).map_err(ArchiveError::Written)?;
        done += read as u64;
    }
}
