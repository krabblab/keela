//! Keeps the native code of programs, so that running one again does not compile it again, and
//! what the user allowed them to do.
//!
//! What is in here runs, so it has to come from this user. The folder is closed to everybody else,
//! and a file that is damaged is not used. Without such a folder there is no cache, and programs
//! only start more slowly.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::program::{Options, ProgramError, Usage, run};

/// How many programs are kept. The one that was not used for the longest time goes first.
const MOST: usize = 50;

/// How the name of each file ends that belongs to the cache.
const ENDING: &str = "keela-program";

/// How the name of a file ends that says that the user agreed to something.
const AGREED: &str = "keela-agreed";

const HASH_BYTES: usize = 32;

#[derive(Debug)]
pub struct Cache {
    folder: PathBuf,
}

impl Cache {
    /// Opens the cache of this user, if there can be one.
    pub fn open() -> Option<Self> {
        Self::in_folder(&folder()?)
    }

    /// Opens a cache in a folder, which is made when it is not there.
    pub fn in_folder(folder: &Path) -> Option<Self> {
        let mut builder = fs::DirBuilder::new();

        builder.recursive(true);

        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);

        builder.create(folder).ok()?;

        is_private(folder).then(|| Self { folder: folder.to_owned() })
    }

    /// Runs the program that was made from these bytes, if it is here.
    pub fn run(&self, source: &[u8], options: impl FnOnce() -> Options) -> Option<Outcome> {
        let path = self.path(source);
        let file = fs::read(&path).ok()?;
        let (hash, program) = file.split_at_checked(HASH_BYTES)?;

        if hash != Sha256::digest(program).as_slice() {
            return None;
        }

        // The oldest go first, so this one is young again. It works without that too.
        let _ = fs::File::open(&path).and_then(|file| file.set_modified(SystemTime::now()));

        // SAFETY: only this user can write in the folder, `keep` wrote the file there, and its hash
        // shows that nothing changed it by accident.
        #[allow(unsafe_code)]
        let ended = unsafe { run(program, options()) };

        match ended {
            // Another version of the engine made it.
            Err(ProgramError::Incompatible(_)) => None,
            ended => Some(ended),
        }
    }

    /// Keeps a program for the next time. When that fails, it is compiled again then.
    pub fn keep(&self, source: &[u8], program: &[u8]) {
        let path = self.path(source);

        // Nobody can read half of a file, and two that write the same one do not disturb each other.
        let part = path.with_extension(format!("{}.part", std::process::id()));
        let file = [Sha256::digest(program).as_slice(), program].concat();

        if fs::write(&part, file).and_then(|()| fs::rename(&part, &path)).is_err() {
            let _ = fs::remove_file(&part);
        }

        self.clean();
    }

    /// Whether the user agreed to exactly this before.
    pub fn is_agreed(&self, what: &[u8]) -> bool {
        self.path(what).with_extension(AGREED).is_file()
    }

    /// Keeps that the user agreed. When that fails, they are asked again the next time. Answers stay,
    /// because each is only an empty file, and losing one asks somebody again.
    pub fn agree(&self, what: &[u8]) {
        let _ = fs::write(self.path(what).with_extension(AGREED), []);
    }

    fn path(&self, source: &[u8]) -> PathBuf {
        let mut hash = Sha256::new();

        hash.update(env!("CARGO_PKG_VERSION"));
        hash.update([0]);
        hash.update(source);

        let name = hash.finalize().iter().fold(String::new(), |mut name, byte| {
            let _ = write!(name, "{byte:02x}");

            name
        });

        self.folder.join(name).with_extension(ENDING)
    }

    /// Removes the programs that were not used for the longest time.
    fn clean(&self) {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();

        let mut programs: Vec<_> = files
            .filter(|file| file.path().extension().is_some_and(|ending| ending == ENDING))
            .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
            .collect();

        programs.sort();

        let old = programs.len().saturating_sub(MOST);

        for (_, path) in programs.drain(..old) {
            let _ = fs::remove_file(path);
        }
    }
}

type Outcome = Result<Usage, ProgramError>;

/// Whether nobody else can put something into a folder.
#[cfg(unix)]
fn is_private(folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    // An administrator could also open the closed folder of somebody else.
    let mine = rustix::process::geteuid().as_raw();

    fs::metadata(folder)
        .is_ok_and(|found| found.uid() == mine && found.mode().trailing_zeros() >= 6)
}

/// The folder for data of programs belongs to its user on Windows.
#[cfg(not(unix))]
fn is_private(_folder: &Path) -> bool {
    true
}

fn folder() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());

    let caches = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Caches"))
    } else {
        from("XDG_CACHE_HOME").or_else(|| from("HOME").map(|home| home.join(".cache")))
    };

    caches.map(|caches| caches.join("keela").join("programs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("keela-cache-{name}-{}", std::process::id()));

        let _ = fs::remove_dir_all(&folder);

        folder
    }

    /// The smallest program there is, which does nothing.
    fn program() -> Vec<u8> {
        let module = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x03\x02\x01\0\x07\x10\x02\x05start\0\0\x04main\0\0\x0a\x04\x01\x02\0\x0b";
        let engine = wasmtime::Engine::new(&crate::config()).unwrap();
        let native = wasmtime::Module::new(&engine, module).unwrap().serialize().unwrap();

        crate::Image::default().join(&native)
    }

    #[test]
    fn an_answer_is_only_for_what_was_asked() {
        let folder = temporary("agreed");
        let cache = Cache::in_folder(&folder).unwrap();

        assert!(!cache.is_agreed(b"this"));

        cache.agree(b"this");

        assert!(cache.is_agreed(b"this"));
        assert!(!cache.is_agreed(b"that"));

        // It is no program.

        assert!(cache.run(b"this", Options::default).is_none());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_kept_program_runs_again_unless_it_is_damaged() {
        let folder = temporary("damaged");
        let cache = Cache::in_folder(&folder).unwrap();

        cache.keep(b"source", &program());

        assert!(matches!(cache.run(b"source", Options::default), Some(Ok(_))));
        assert!(cache.run(b"another source", Options::default).is_none());

        let path = cache.path(b"source");
        let mut file = fs::read(&path).unwrap();

        *file.last_mut().unwrap() ^= 1;
        fs::write(&path, file).unwrap();

        assert!(cache.run(b"source", Options::default).is_none());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_programs_used_last_are_kept_and_other_files_stay() {
        let folder = temporary("old");
        let cache = Cache::in_folder(&folder).unwrap();

        fs::write(folder.join("notes.txt"), "mine").unwrap();

        for number in 0..MOST + 3 {
            cache.keep(&number.to_le_bytes(), b"program");
        }

        assert_eq!(fs::read_dir(&folder).unwrap().count(), MOST + 1);
        assert!(folder.join("notes.txt").exists());

        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_others_can_write_to_is_no_cache() {
        use std::os::unix::fs::PermissionsExt;

        let folder = temporary("open");

        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();

        assert!(Cache::in_folder(&folder).is_none());

        fs::remove_dir_all(folder).unwrap();
    }
}
