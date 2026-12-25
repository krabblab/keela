//! Where Keela keeps things for its user, closed to everybody else.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// The folder for what can be made again.
pub fn caches() -> Option<PathBuf> {
    let caches = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Caches"))
    } else {
        from("XDG_CACHE_HOME").or_else(|| from("HOME").map(|home| home.join(".cache")))
    };

    caches.map(|caches| caches.join("keela"))
}

/// The folder for what the user would miss.
pub fn data() -> Option<PathBuf> {
    let data = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        from("XDG_DATA_HOME").or_else(|| from("HOME").map(|home| home.join(".local/share")))
    };

    data.map(|data| data.join("keela"))
}

/// The folder of the user.
pub fn home() -> Option<PathBuf> {
    from(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

fn from(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

/// Makes a folder that only this user can open.
pub fn make_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();

    builder.recursive(true);

    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);

    builder.create(folder)
}

/// Whether nobody else can put something into a folder.
#[cfg(unix)]
pub fn is_private(folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    // An administrator could also open the closed folder of somebody else.
    let mine = rustix::process::geteuid().as_raw();

    fs::metadata(folder)
        .is_ok_and(|found| found.uid() == mine && found.mode().trailing_zeros() >= 6)
}

/// The folder for data of programs belongs to its user on Windows.
#[cfg(not(unix))]
pub fn is_private(_folder: &Path) -> bool {
    true
}

/// Holds a file for this process until the result is dropped. Nothing comes back when somebody else
/// holds it all the time.
pub fn lock(path: &Path, most: Duration) -> io::Result<Option<File>> {
    let mut options = File::options();

    let file = options.write(true).create(true).truncate(false).open(path)?;
    let until = Instant::now() + most;

    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if Instant::now() > until => return Ok(None),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(50)),
        }
    }
}
