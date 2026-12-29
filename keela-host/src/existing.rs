//! Reads the files of a target, which anybody could have written.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use keela_target::{Description, Existing, Left, Location, Pattern, Scope};

use crate::elsewhere::{Folders, Root};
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

/// How many files inside of folders are named that are left out. After that, one line stands for the
/// rest.
const MOST_LEFT: usize = 50;

/// The same for the places of a target itself. Only a pattern can find that many.
const MOST_PLACES_LEFT: usize = 1_000;

/// What a target has in a project or in the home of a person.
#[derive(Debug, Default)]
pub struct Gathered {
    pub files: Vec<Existing>,
    /// Places of the target that were not read as a whole. No number of other files hides them.
    pub places_left: Vec<Left>,
    /// What was not read inside of the folders of the target.
    pub left: Vec<Left>,
    bytes: u64,
    entries: usize,
    /// The places of the target, and the files that its patterns found.
    places: BTreeSet<String>,
    /// What was looked at, so that a folder around a place does not read it again.
    seen: BTreeSet<String>,
    /// How many more there are that nobody named.
    more_places: usize,
    more: usize,
}

/// Reads what a target says it reads. Nothing outside of `root` is reached, also not through a link.
///
/// # Errors
///
/// Fails when `root` cannot be opened.
pub fn gather(root: &Path, target: &Description, scope: Scope) -> io::Result<Gathered> {
    gather_with(root, &Folders::new(), target, scope)
}

/// The same with the folders that are somewhere else.
///
/// # Errors
///
/// Fails when `root` or one of them cannot be opened.
pub fn gather_with(
    root: &Path,
    elsewhere: &Folders,
    target: &Description,
    scope: Scope,
) -> io::Result<Gathered> {
    let folder = Root::open(root, elsewhere)?;
    let mut gathered = Gathered::default();

    let reads = || target.reads.iter().filter(|place| place.scope == scope);
    let patterns: Vec<_> = reads().filter_map(Location::pattern).collect();

    let mut places: Vec<_> = reads()
        .filter(|place| place.pattern().is_none())
        .map(|place| place.path.as_str())
        .collect();

    places.sort_unstable();
    places.dedup();

    let named = places.iter().map(|place| place.trim_end_matches('/'));
    let named = named.chain(patterns.iter().map(|pattern| pattern.folder));

    gathered.places = named.map(str::to_owned).collect();

    let (folders, files): (Vec<_>, Vec<_>) =
        places.into_iter().partition(|place| place.ends_with('/'));

    // Folders can use up every limit, so the files that a target names come first.
    for file in files {
        gathered.look(&folder, file, DEEPEST);
    }

    for pattern in patterns {
        gathered.look_for(&folder, pattern);
    }

    // One folder can be inside of another one.
    let is_inside =
        |place: &&&str| folders.iter().any(|other| other != *place && place.starts_with(other));

    for place in folders.iter().filter(|place| !is_inside(place)) {
        gathered.look(&folder, place.trim_end_matches('/'), DEEPEST);
    }

    gathered.files.sort_by(|one, other| one.path.cmp(&other.path));

    let Gathered { places_left, left, more_places, more, .. } = &mut gathered;

    for (left, more) in [(places_left, *more_places), (left, *more)] {
        if more > 0 {
            left.push(Left {
                what: format!("{more} more files"),
                why: "they are left out for reasons like these".to_owned(),
            });
        }
    }

    Ok(gathered)
}

impl Gathered {
    fn look(&mut self, folder: &Root, path: &str, deeper: usize) {
        if !self.seen.insert(path.to_owned()) {
            return;
        }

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

        let read = folder
            .open_file(path)
            .and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));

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

    fn look_into(&mut self, folder: &Root, path: &str, deeper: usize) {
        let Some(deeper) = deeper.checked_sub(1) else {
            return self.leave(path, "it is too deep inside of other folders");
        };

        for name in self.names_in(folder, path) {
            let inner = format!("{path}/{}", name.to_string_lossy());

            if name.to_str().is_some_and(|name| !name.contains(char::is_control)) {
                self.look(folder, &inner, deeper);
            } else {
                self.leave(&inner, "its name has characters that cannot be shown");
            }
        }
    }

    /// Reads the files in one folder whose names fit. The others there are none of its business.
    fn look_for(&mut self, folder: &Root, pattern: Pattern<'_>) {
        if let Some(why) = folder.away(pattern.folder) {
            return self.leave(pattern.folder, why);
        }

        if !folder.is_dir(pattern.folder) {
            return;
        }

        for name in self.names_in(folder, pattern.folder) {
            let name = name.to_string_lossy();
            let path = format!("{}/{name}", pattern.folder);

            if !pattern.fits(&name) {
                continue;
            }

            self.places.insert(path.clone());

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
    fn names_in(&mut self, folder: &Root, path: &str) -> Vec<OsString> {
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
        let (left, more, most) = if self.places.contains(path) {
            (&mut self.places_left, &mut self.more_places, MOST_PLACES_LEFT)
        } else {
            (&mut self.left, &mut self.more, MOST_LEFT)
        };

        let one = Left { what: printable(path), why: why.to_owned() };

        // A pattern and a folder around it can both come here.
        if left.contains(&one) {
            return;
        }

        if left.len() >= most {
            *more += 1;
        } else {
            left.push(one);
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
