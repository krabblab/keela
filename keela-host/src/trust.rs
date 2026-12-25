//! Whether Keela can run a program that it found by its name, because nobody else could have put another one there.

use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::files::cause;

/// How a file is, without its content. It says at once when somebody changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// Where all links end.
    real: PathBuf,
    length: u64,
    changed: Option<SystemTime>,
    /// The number of the file, which another one with the same name does not have.
    number: u64,
}

impl Stamp {
    fn new(path: &Path) -> io::Result<Self> {
        let real = path.canonicalize()?;
        let found = real.metadata()?;

        Ok(Self {
            real,
            length: found.len(),
            changed: found.modified().ok(),
            number: number_of(&found),
        })
    }

    pub fn is_of(&self, path: &Path) -> bool {
        Self::new(path).is_ok_and(|now| now == *self)
    }
}

#[cfg(unix)]
fn number_of(found: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(found)
}

#[cfg(not(unix))]
fn number_of(_found: &Metadata) -> u64 {
    0
}

/// The checksum of a program, and how its file is.
///
/// # Errors
///
/// Fails when it cannot be read.
pub fn stamp(path: &Path) -> Result<(String, Stamp), String> {
    let failed = |error: io::Error| format!("cannot read {}: {}", path.display(), cause(&error));

    let stamp = Stamp::new(path).map_err(failed)?;
    let mut file = File::open(&stamp.real).map_err(failed)?;
    let mut sum = Sha256::new();
    let mut part = vec![0; 1 << 16];

    loop {
        match file.read(&mut part) {
            Ok(0) => break,
            Ok(length) => sum.update(&part[..length]),

            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(failed(error)),
        }
    }

    let sum = sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect();

    Ok((sum, stamp))
}

/// Looks whether only this user and an administrator could have chosen what runs at a path. The folders in `strange`
/// came with a setup, so whoever wrote that wrote them, too.
///
/// # Errors
///
/// Fails when somebody else could have.
pub fn check(program: &Path, strange: &[PathBuf]) -> Result<(), String> {
    let shown = program.display();

    let real =
        program.canonicalize().map_err(|error| format!("cannot use {shown}: {}", cause(&error)))?;

    let above = program.parent().and_then(|folder| folder.canonicalize().ok());

    for path in above.iter().chain([&real]) {
        if let Some(folder) = strange.iter().find(|folder| path.starts_with(folder)) {
            return Err(format!(
                "the first `{}` in the folders of `PATH` is {shown}, which came with the folder {}. Keela runs no program \
                 of a project, so take its folder out of `PATH`",
                program.file_name().unwrap_or_default().display(),
                folder.display()
            ));
        }
    }

    // A link in between can be in another folder than its target.
    for path in [program, &real] {
        if let Some(open) = open_place(path) {
            return Err(format!(
                "others can put another program in the place of {shown}, because {} does not belong only to you or an \
                 administrator",
                open.display()
            ));
        }
    }

    Ok(())
}

/// The first place on the way to a file that somebody else can write to.
#[cfg(unix)]
fn open_place(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;

    /// Files in such a folder can only be moved by whoever has them.
    const STICKY: u32 = 0o1000;

    /// Below this, a group belongs to the system, and only an administrator puts somebody into it.
    const FIRST_GROUP: u32 = if cfg!(target_os = "macos") { 500 } else { 1000 };

    let me = rustix::process::geteuid().as_raw();
    let my_group = rustix::process::getegid().as_raw();

    // In a container, the administrator can have another number.
    let root = Path::new("/").metadata().ok()?.uid();

    let is_closed = |path: &Path| {
        path.metadata().is_ok_and(|found| {
            let (mode, group) = (found.mode(), found.gid());
            let is_sticky = found.is_dir() && mode & STICKY != 0;
            let is_mine = [me, 0, root].contains(&found.uid());

            let is_for_all = mode & 0o002 != 0 && !is_sticky;

            let is_for_others =
                mode & 0o020 != 0 && group != my_group && group >= FIRST_GROUP && !is_sticky;

            is_mine && !is_for_all && !is_for_others
        })
    };

    path.ancestors().find(|path| !is_closed(path)).map(Path::to_owned)
}

/// On Windows, a folder says this in a way that Keela does not read.
#[cfg(not(unix))]
fn open_place(_path: &Path) -> Option<PathBuf> {
    None
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;
    use crate::folders::Temporary;

    fn mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn a_program_is_only_run_where_nobody_else_can_put_one() {
        let folder = Temporary::new("trust").unwrap();
        let (bin, shop) = (folder.path().join("bin"), folder.path().join("shop"));

        for folder in [&bin, &shop] {
            fs::create_dir(folder).unwrap();
        }

        let (desk, planted) = (bin.join("desk"), shop.join("desk"));

        for file in [&desk, &planted] {
            fs::write(file, "#!/bin/sh\n").unwrap();
            mode(file, 0o755);
        }

        let strange = [shop.canonicalize().unwrap()];

        assert_eq!(check(&desk, &strange), Ok(()));
        assert!(check(&planted, &strange).unwrap_err().contains("came with the folder"));

        // Neither does a link make it another one, in any direction.

        symlink(&planted, bin.join("linked")).unwrap();
        symlink(&desk, shop.join("linked")).unwrap();

        assert!(check(&bin.join("linked"), &strange).is_err());
        assert!(check(&shop.join("linked"), &strange).is_err());

        for (path, open, closed) in [(&bin, 0o777, 0o755), (&desk, 0o757, 0o755)] {
            mode(path, open);

            assert!(check(&desk, &[]).unwrap_err().contains("others can put another program"));

            mode(path, closed);
        }

        // Everybody has a folder for temporary files, and in it only their own.

        mode(&bin, 0o1777);

        assert_eq!(check(&desk, &[]), Ok(()));
    }

    #[test]
    fn a_stamp_sees_another_file_with_the_same_name() {
        let folder = Temporary::new("stamp").unwrap();
        let (desk, other) = (folder.path().join("desk"), folder.path().join("other"));

        fs::write(&desk, "one").unwrap();

        let (sum, first) = stamp(&desk).unwrap();

        assert_eq!(sum, crate::targets::checksum(b"one"));
        assert!(first.is_of(&desk));

        fs::write(&other, "two").unwrap();
        fs::rename(&other, &desk).unwrap();

        assert!(!first.is_of(&desk));
    }
}
