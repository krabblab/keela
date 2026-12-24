//! Reads the files of a target, which anybody could have written.

use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use cap_std::ambient_authority;
use cap_std::fs::Dir;
use keela_target::{Description, Existing, Left, Location, Pattern, Scope};

use crate::stop::printable;

/// Real setups have a few hundred files.
const MOST_FILES: usize = 1_000;

/// More than a text for an agent ever has.
const MOST_BYTES: u64 = 1_000_000;

/// All of them go to the plugin in one message.
const MOST_TOGETHER: u64 = 8_000_000;

/// How far folders can be inside of each other.
const DEEPEST: usize = 16;

/// How much one folder can have. One with more must not keep the others from being read.
const MOST_IN_FOLDER: usize = 5_000;

/// How many files and folders are looked at, also those that are left out.
const MOST_ENTRIES: usize = 50_000;

/// How many files are named that are left out. After that, one line stands for the rest.
const MOST_LEFT: usize = 50;

/// What a target has in a project or in the home of a person.
#[derive(Debug, Default)]
pub struct Gathered {
    pub files: Vec<Existing>,
    /// What is there and was not read.
    pub left: Vec<Left>,
    bytes: u64,
    entries: usize,
    /// How many more there are that nobody named.
    more: usize,
}

/// Reads what a target says it reads. Nothing outside of `root` is reached, also not through a link.
///
/// # Errors
///
/// Fails when `root` cannot be opened.
pub fn gather(root: &Path, target: &Description, scope: Scope) -> io::Result<Gathered> {
    let folder = Dir::open_ambient_dir(root, ambient_authority())?;
    let mut gathered = Gathered::default();

    let mut places: Vec<_> = target
        .reads
        .iter()
        .filter(|place| place.scope == scope && place.pattern().is_none())
        .map(|place| place.path.trim_end_matches('/'))
        .collect();

    places.sort_unstable();
    places.dedup();

    // One place can be inside of another one.
    let is_inside = |place: &&&str| {
        let holds =
            |other: &&str| place.strip_prefix(other).is_some_and(|rest| rest.starts_with('/'));

        places.iter().any(holds)
    };

    for place in places.iter().filter(|place| !is_inside(place)) {
        gathered.look(&folder, place, DEEPEST);
    }

    let patterns = target.reads.iter().filter(|place| place.scope == scope);

    for pattern in patterns.filter_map(Location::pattern) {
        gathered.look_for(&folder, pattern);
    }

    gathered.files.sort_by(|one, other| one.path.cmp(&other.path));

    if gathered.more > 0 {
        gathered.left.push(Left {
            what: format!("{} more files", gathered.more),
            why: "they are left out for reasons like these".to_owned(),
        });
    }

    Ok(gathered)
}

impl Gathered {
    fn look(&mut self, folder: &Dir, path: &str, deeper: usize) {
        let is_link = match folder.symlink_metadata(path) {
            Ok(found) => found.is_symlink(),
            Err(error) if error.kind() == ErrorKind::NotFound => return,
            Err(error) => return self.leave(path, &error.to_string()),
        };

        let found = match folder.metadata(path) {
            Ok(found) => found,
            Err(_) if is_link => return self.leave(path, "it is a link that leads elsewhere"),
            Err(error) => return self.leave(path, &error.to_string()),
        };

        // A link to a folder can lead back to where it is.
        if found.is_dir() && is_link {
            return self.leave(path, "it is a link to a folder");
        }

        if found.is_dir() {
            return self.look_into(folder, path, deeper);
        }

        if !found.is_file() {
            return self.leave(path, "it is no file");
        }

        if found.len() > MOST_BYTES {
            return self.leave(path, "it is too large");
        }

        if self.files.len() >= MOST_FILES || self.bytes + found.len() > MOST_TOGETHER {
            return self.leave(path, "there are too many files");
        }

        let mut bytes = Vec::new();

        let read =
            folder.open(path).and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));

        if let Err(error) = read {
            return self.leave(path, &error.to_string());
        }

        // Somebody can write to it at this moment.
        self.bytes += bytes.len() as u64;

        if bytes.len() as u64 > MOST_BYTES {
            return self.leave(path, "it is too large");
        }

        match String::from_utf8(bytes) {
            Ok(text) if !text.contains('\0') => self.files.push(Existing {
                path: path.to_owned(),
                text,
                is_executable: is_executable(&found),
            }),

            _ => self.leave(path, "it is no text"),
        }
    }

    fn look_into(&mut self, folder: &Dir, path: &str, deeper: usize) {
        let Some(deeper) = deeper.checked_sub(1) else {
            return self.leave(path, "it is too deep inside of other folders");
        };

        for name in self.names_in(folder, path) {
            match name.to_str() {
                Some(name) if !name.contains(char::is_control) => {
                    self.look(folder, &format!("{path}/{name}"), deeper);
                }

                _ => {
                    let shown = format!("{path}/{}", name.to_string_lossy());

                    self.leave(&shown, "its name has characters that cannot be shown");
                }
            }
        }
    }

    /// Reads the files in one folder whose names fit. The others there are none of its business.
    fn look_for(&mut self, folder: &Dir, pattern: Pattern<'_>) {
        if !folder.is_dir(pattern.folder) {
            return;
        }

        for name in self.names_in(folder, pattern.folder) {
            let name = name.to_string_lossy();
            let path = format!("{}/{name}", pattern.folder);

            // Another place can have it too.
            if !pattern.fits(&name) || self.files.iter().any(|file| file.path == path) {
                continue;
            }

            if folder.is_dir(&path) {
                self.leave(&path, "it is no file");
            } else if name.contains(char::is_control) {
                self.leave(&path, "its name has characters that cannot be shown");
            } else {
                self.look(folder, &path, DEEPEST);
            }
        }
    }

    /// What is in a folder, in order. Nothing comes back when there is too much.
    fn names_in(&mut self, folder: &Dir, path: &str) -> Vec<OsString> {
        // One more than fits shows that there are too many.
        let room = MOST_ENTRIES.saturating_sub(self.entries).min(MOST_IN_FOLDER);

        let names = folder.read_dir(path).and_then(|entries| {
            entries
                .take(room + 1)
                .map(|entry| Ok(entry?.file_name()))
                .collect::<io::Result<Vec<_>>>()
        });

        let mut names = match names {
            Ok(names) => names,

            Err(error) => {
                self.leave(path, &error.to_string());

                return Vec::new();
            }
        };

        self.entries += names.len();

        if names.len() > room {
            self.leave(path, "there are too many files");

            return Vec::new();
        }

        names.sort_unstable();
        names
    }

    fn leave(&mut self, path: &str, why: &str) {
        if self.left.len() >= MOST_LEFT {
            self.more += 1;
        } else {
            self.left.push(Left { what: printable(path), why: why.to_owned() });
        }
    }
}

#[cfg(unix)]
fn is_executable(found: &cap_std::fs::Metadata) -> bool {
    use cap_std::fs::PermissionsExt;

    found.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &cap_std::fs::Metadata) -> bool {
    false
}
