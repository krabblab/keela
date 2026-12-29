//! Whether Keela can run a program that it found by its name, because nobody else could have put another one there.

use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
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
    let way = way_to(program);

    for path in above.iter().chain([&real]).chain(way.iter().map(|step| &step.path)) {
        if let Some(folder) = strange.iter().find(|folder| path.starts_with(folder)) {
            return Err(format!(
                "the first `{}` in the folders of `PATH` is {shown}, which came with the folder {}. Keela runs no program \
                 of a project, so take its folder out of `PATH`",
                program.file_name().unwrap_or_default().display(),
                folder.display()
            ));
        }
    }

    if let Some(open) = way.iter().find(|step| !is_closed(step)) {
        return Err(format!(
            "others can put another program in the place of {shown}, because {} does not belong only to you or an \
             administrator",
            open.path.display()
        ));
    }

    Ok(())
}

/// Whether a program that runs may find others in a folder: the same as for that program itself.
pub fn is_safe_folder(folder: &Path, strange: &[PathBuf]) -> bool {
    let Ok(real) = folder.canonicalize() else { return false };

    // There, others can only add files. That is enough when nobody looks at them.
    if is_sticky(&real) {
        return false;
    }

    way_to(folder)
        .iter()
        .all(|step| is_closed(step) && !strange.iter().any(|folder| step.path.starts_with(folder)))
        && !strange.iter().any(|folder| real.starts_with(folder))
}

/// A place that decides where a path leads.
struct Step {
    path: PathBuf,
    #[cfg_attr(not(unix), allow(dead_code, reason = "nothing is asked about it there"))]
    is_link: bool,
}

/// Every folder, link, and file that a path passes. Each link can be in another folder than its target, and whoever
/// can write there can change where the path leads.
fn way_to(path: &Path) -> Vec<Step> {
    /// As many as the system follows.
    const MOST_LINKS: usize = 40;

    let parts = |path: &Path| -> Vec<PathBuf> {
        path.components().rev().map(|part| PathBuf::from(part.as_os_str())).collect()
    };

    let mut left = parts(path);
    let mut here = PathBuf::new();
    let mut way = Vec::new();
    let mut links = 0;

    while let Some(part) = left.pop() {
        if part.components().next() == Some(Component::ParentDir) {
            here.pop();

            continue;
        }

        // A root takes the place of everything before it.
        let next = here.join(&part);

        match next.read_link() {
            Ok(target) if links < MOST_LINKS => {
                links += 1;
                left.extend(parts(&target));
                way.push(Step { path: next, is_link: true });
            }

            _ => {
                here.clone_from(&next);
                way.push(Step { path: next, is_link: false });
            }
        }
    }

    way
}

/// Whether files in a folder can only be moved by whoever has them, as in the one for temporary files.
#[cfg(unix)]
fn is_sticky(folder: &Path) -> bool {
    const STICKY: u32 = 0o1000;

    folder.metadata().is_ok_and(|found| {
        found.is_dir() && std::os::unix::fs::MetadataExt::mode(&found) & STICKY != 0
    })
}

#[cfg(not(unix))]
fn is_sticky(_folder: &Path) -> bool {
    false
}

/// Whether other people can be in a group.
#[cfg(unix)]
pub(crate) fn is_shared(group: u32) -> bool {
    /// Below this, a group belongs to the system, and only an administrator puts somebody into it.
    const FIRST_GROUP: u32 = if cfg!(target_os = "macos") { 500 } else { 1000 };

    /// The one that has everybody: `staff` on macOS, and `users` elsewhere.
    const EVERYBODY: u32 = if cfg!(target_os = "macos") { 20 } else { 100 };

    let my_group = rustix::process::getegid().as_raw();

    group == EVERYBODY || (group != my_group && group >= FIRST_GROUP)
}

/// Whether nobody else can write to a place.
#[cfg(unix)]
fn is_closed(step: &Step) -> bool {
    use std::os::unix::fs::MetadataExt;

    let me = rustix::process::geteuid().as_raw();

    // In a container, the administrator can have another number.
    let root = Path::new("/").metadata().map_or(0, |found| found.uid());

    let Ok(found) = step.path.symlink_metadata() else { return false };

    let (mode, group) = (found.mode(), found.gid());
    let is_mine = [me, 0, root].contains(&found.uid());

    // Nobody can write to a link, whatever its mode says.
    if step.is_link {
        return is_mine;
    }

    let is_open = mode & 0o002 != 0 || (mode & 0o020 != 0 && is_shared(group));

    is_mine && (!is_open || is_sticky(&step.path))
}

/// On Windows, a folder says this in a way that Keela does not read.
#[cfg(not(unix))]
fn is_closed(_step: &Step) -> bool {
    true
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

        assert!(is_safe_folder(&bin, &[]));

        mode(&bin, 0o1777);

        assert_eq!(check(&desk, &[]), Ok(()));
        assert!(!is_safe_folder(&bin, &[]), "others can put more programs there");
    }

    #[test]
    fn every_link_on_the_way_counts() {
        let folder = Temporary::new("links").unwrap();
        let home = folder.path().canonicalize().unwrap();

        let [bin, shared, lib, shop] = ["bin", "shared", "lib", "shop"].map(|name| {
            let folder = home.join(name);

            fs::create_dir(&folder).unwrap();
            mode(&folder, 0o755);

            folder
        });

        fs::write(lib.join("desk"), "#!/bin/sh\n").unwrap();
        mode(&lib.join("desk"), 0o755);
        symlink("../lib/desk", shared.join("desk")).unwrap();
        symlink(shared.join("desk"), bin.join("desk")).unwrap();
        symlink(&shared, home.join("other")).unwrap();

        let desk = bin.join("desk");

        assert_eq!(check(&desk, std::slice::from_ref(&shop)), Ok(()));
        assert!(check(&desk, std::slice::from_ref(&shared)).unwrap_err().contains("came with"));
        assert!(is_safe_folder(&bin, std::slice::from_ref(&shop)));

        // Others could have the link in the middle lead somewhere else.
        mode(&shared, 0o777);

        assert!(check(&desk, &[]).unwrap_err().contains("shared does not belong only to you"));
        assert!(is_safe_folder(&bin, &[]));
        assert!(!is_safe_folder(&home.join("other"), &[]));
        assert!(!is_safe_folder(&home.join("none"), &[]));
        assert!(!is_safe_folder(&shop, std::slice::from_ref(&shop)));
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
